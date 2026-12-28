use std::{
    io,
    net::{TcpListener, TcpStream},
    thread::{self, JoinHandle},
};

use super::{
    Connection, END_DATA, INIT_COMMAND_ACK, INIT_COMMAND_REQUEST, INIT_EVENT_ACK,
    INIT_EVENT_REQUEST, INIT_FAIL, Identity, MORE_DATA, OPERATION_REQUEST, OPERATION_RESPONSE,
    PHASE_OUT, PROBE_REQUEST, PROBE_RESPONSE, START_DATA, expect, read, write,
};
use crate::{
    editor::{Editor, Observer, Report, Shoot},
    fake::FakeCamera,
    ptp::{Result, Session, Value, Wire, container},
    sony,
};

/// How the simulated camera behaves on the network.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Manner {
    Good,
    Refuses,
    /// Sends a packet of this type instead of data.
    Confuses(u32),
}

/// Puts the simulated camera on a real network connection, until the computer leaves.
pub(super) fn serve(
    mut camera: FakeCamera,
    manner: Manner,
) -> io::Result<(u16, JoinHandle<FakeCamera>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let camera = thread::spawn(move || {
        let _ = answer(&listener, &mut camera, manner);
        camera
    });
    Ok((port, camera))
}

fn answer(listener: &TcpListener, camera: &mut FakeCamera, manner: Manner) -> io::Result<()> {
    let mut commands = listener.accept()?.0;
    let greeting = expect(&mut commands, INIT_COMMAND_REQUEST)?;
    assert_eq!(greeting[..16], [7; 16]);
    assert_eq!(greeting[16..], [b'm', 0, b'e', 0, 0, 0, 0, 0, 1, 0]);
    if manner == Manner::Refuses {
        return write(&mut commands, INIT_FAIL, &[1, 0, 0, 0]);
    }
    write(&mut commands, INIT_COMMAND_ACK, &[9, 0, 0, 0, 1, 2, 3])?;
    let mut events = listener.accept()?.0;
    assert_eq!(expect(&mut events, INIT_EVENT_REQUEST)?, [9, 0, 0, 0]);
    write(&mut events, INIT_EVENT_ACK, &[])?;
    write(&mut events, 8, &[1, 0xC2, 0, 0, 0, 0])?; // An event, to be ignored.
    write(&mut events, PROBE_REQUEST, &[])?;
    expect(&mut events, PROBE_RESPONSE)?;
    loop {
        let request = expect(&mut commands, OPERATION_REQUEST)?;
        let (phase, command) = request.split_at(4);
        let code = u16::from_le_bytes([command[0], command[1]]);
        let transaction = [command[2], command[3], command[4], command[5]];
        let number = u32::from_le_bytes(transaction);
        let mut wire = &mut *camera;
        wire.send(&container(1, code, number, &command[6..]))?;
        if phase == PHASE_OUT.to_le_bytes() {
            let start = expect(&mut commands, START_DATA)?;
            let data = expect(&mut commands, END_DATA)?;
            assert_eq!(start[..4], transaction);
            assert_eq!(start[4..], ((data.len() - 4) as u64).to_le_bytes());
            wire.send(&container(2, code, number, &data[4..]))?;
        }
        let (mut kind, mut code, mut payload) = from_camera(&mut wire)?;
        if kind == 2 {
            if let Manner::Confuses(kind) = manner {
                write(&mut commands, kind, &transaction)?;
                continue;
            }
            send_data(&mut commands, transaction, &payload)?;
            (kind, code, payload) = from_camera(&mut wire)?;
        }
        assert_eq!(kind, 3);
        let response = [&code.to_le_bytes()[..], &transaction, &payload].concat();
        write(&mut commands, OPERATION_RESPONSE, &response)?;
    }
}

/// In two parts, as the camera may.
fn send_data(commands: &mut TcpStream, transaction: [u8; 4], data: &[u8]) -> io::Result<()> {
    let size = (data.len() as u64).to_le_bytes();
    write(commands, START_DATA, &[&transaction[..], &size].concat())?;
    let (first, second) = data.split_at(data.len() / 2);
    write(commands, MORE_DATA, &[&transaction[..], first].concat())?;
    write(commands, END_DATA, &[&transaction[..], second].concat())
}

fn from_camera(camera: &mut impl Wire) -> io::Result<(u16, u16, Vec<u8>)> {
    let mut header = [0; 12];
    camera.receive(&mut header)?;
    let length = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let mut payload = vec![0; length as usize - 12];
    camera.receive(&mut payload)?;
    let field = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);
    Ok((field(4), field(6), payload))
}

fn connect(port: u16) -> io::Result<Connection> {
    let open = || TcpStream::connect(("127.0.0.1", port));
    let identity = Identity {
        id: [7; 16],
        name: "me".to_owned(),
    };
    Connection::open(open()?, open, &identity)
}

fn finish(camera: JoinHandle<FakeCamera>) -> FakeCamera {
    camera.join().unwrap_or_default()
}

struct Names(Vec<String>);

impl Observer for Names {
    fn changed(&mut self, _: &Report) -> io::Result<()> {
        Ok(())
    }

    fn ready(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn saved(&mut self, photo: &crate::capture::Saved) -> io::Result<()> {
        let name = photo.path.file_name().unwrap_or_default();
        self.0.push(name.to_string_lossy().into_owned());
        Ok(())
    }
}

#[test]
fn everything_works_as_over_usb() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.property(0xD222).current = Value::Unsigned(0x11);
    camera.exposures = vec![vec![("A.ARW".to_owned(), vec![5; 300_000])]].into();
    let before = camera.properties.clone();
    let (port, camera) = serve(camera, Manner::Good)?;

    let mut session = Session::open(connect(port)?)?;
    let info = session.device_info()?;
    assert_eq!(info.model, "ILCE-7RM5");
    sony::connect(&mut session)?;
    let properties = sony::properties(&mut session)?;
    let mut editor = Editor::new(&mut session, &info, &properties, home.path());
    let wanted = [("iso".to_owned(), "800".to_owned())];
    assert_eq!(editor.change(&wanted, false)?.changes[0].to, "800");
    let request = Shoot {
        directory: home.path().join("photos"),
        count: 1,
        every: std::time::Duration::ZERO,
        with: Vec::new(),
        only_computer: false,
        pixel_shift: false,
    };
    let mut names = Names(Vec::new());
    editor.shoot(&request, &|| false, &mut names)?;
    assert_eq!(names.0, ["A.ARW"]);
    let photo = std::fs::read(home.path().join("photos/A.ARW"))?;
    assert_eq!(photo, vec![5; 300_000]);
    let properties = sony::properties(&mut session)?;
    let mut editor = Editor::new(&mut session, &info, &properties, home.path());
    assert_eq!(editor.undo(false)?.changes[0].to, "auto");
    session.close()?;

    let camera = finish(camera);
    assert_eq!(camera.requests.last(), Some(&0x1003));
    let changed = camera.properties.iter().zip(&before);
    let changed: Vec<_> = changed
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.code)
        .collect();
    assert_eq!(changed, Vec::<u16>::new(), "everything is as before");
    Ok(())
}

#[test]
fn operations_outside_the_allowlist_are_not_sent() -> Result<()> {
    let (port, camera) = serve(FakeCamera::a7r5(), Manner::Good)?;
    let mut session = Session::open(connect(port)?)?;
    assert!(session.read(0x100B, &[]).is_err()); // DeleteObject.
    session.close()?;
    assert_eq!(finish(camera).requests, [0x1002, 0x1003]);
    Ok(())
}

#[test]
fn a_refused_or_confused_connection_is_an_error() -> Result<()> {
    let (port, camera) = serve(FakeCamera::a7r5(), Manner::Refuses)?;
    let refused = connect(port).err().map(|error| error.kind());
    assert_eq!(refused, Some(io::ErrorKind::ConnectionRefused));
    finish(camera);
    for kind in [MORE_DATA, PROBE_REQUEST] {
        let (port, camera) = serve(FakeCamera::a7r5(), Manner::Confuses(kind))?;
        let mut session = Session::open(connect(port)?)?;
        let error = session.device_info().err().map(|error| error.to_string());
        assert!(error.is_some_and(|error| error.contains(&format!("packet type {kind}"))));
        drop(session);
        finish(camera);
    }
    Ok(())
}

#[test]
fn broken_packets_are_refused_without_waiting_or_filling_memory() {
    let short = |bytes: &[u8]| read(&mut &bytes[..]).err().map(|error| error.kind());
    assert_eq!(
        short(&[7, 0, 0, 0, 7, 0, 0, 0]),
        Some(io::ErrorKind::InvalidData)
    );
    assert_eq!(
        short(&[255, 255, 255, 255, 7, 0, 0, 0]),
        Some(io::ErrorKind::InvalidData)
    );
    assert_eq!(
        short(&[9, 0, 0, 0, 7, 0, 0, 0]),
        Some(io::ErrorKind::UnexpectedEof)
    );
    // Announces 256 MB and sends one byte.
    assert_eq!(
        short(&[0, 0, 0, 16, 7, 0, 0, 0, 1]),
        Some(io::ErrorKind::UnexpectedEof)
    );
}

#[test]
fn containers_must_come_in_order() -> io::Result<()> {
    let (port, camera) = serve(FakeCamera::a7r5(), Manner::Good)?;
    let mut connection = connect(port)?;
    assert!(connection.send(&container(2, 0x9205, 0, &[1])).is_err());
    assert!(connection.send(&[1, 2, 3]).is_err());
    drop(connection);
    assert!(finish(camera).requests.is_empty());
    Ok(())
}
