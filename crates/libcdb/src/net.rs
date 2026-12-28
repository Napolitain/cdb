//! PTP over a network connection (PTP/IP). Experimental.
//!
//! It carries the same operations as USB, so [`crate::ptp::Session`] and its allowlists are
//! the same. Sources: Sony's "Camera Control PTP 3 Reference" (pages 36 to 41), the packets in
//! gPhoto's PTP/IP documentation, and `camlibs/ptp2/ptpip.c` of libgphoto2.
//!
//! [`Connection`] encrypts nothing. Its streams come from the SSH tunnel of [`ssh`].

use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    thread,
    time::Duration,
};

use crate::ptp::{COMMAND, DATA, HEADER_LEN, MAX_REPLY, RESPONSE, Reader, Wire, container};

pub mod known;
pub mod ssh;

/// Port of the camera for PTP/IP.
pub const PORT: u16 = 15740;

const TIMEOUT: Duration = Duration::from_secs(10);
const PACKET_HEADER: usize = 8;
const VERSION: u32 = 0x0001_0000;
/// No data, or data from the camera.
const PHASE_IN: u32 = 1;
const PHASE_OUT: u32 = 2;

const INIT_COMMAND_REQUEST: u32 = 1;
const INIT_COMMAND_ACK: u32 = 2;
const INIT_EVENT_REQUEST: u32 = 3;
const INIT_EVENT_ACK: u32 = 4;
const INIT_FAIL: u32 = 5;
const OPERATION_REQUEST: u32 = 6;
const OPERATION_RESPONSE: u32 = 7;
const START_DATA: u32 = 9;
const MORE_DATA: u32 = 10;
const END_DATA: u32 = 12;
const PROBE_REQUEST: u32 = 13;
const PROBE_RESPONSE: u32 = 14;

/// How the computer introduces itself to the camera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// Stays the same for a computer.
    pub id: [u8; 16],
    /// Name the camera can show.
    pub name: String,
}

/// An open network connection to a camera.
#[derive(Debug)]
pub struct Connection {
    commands: TcpStream,
    events: TcpStream,
    /// The operation to send once it is clear whether data follows: its container.
    pending: Option<Vec<u8>>,
    /// Code of the running operation.
    operation: u16,
    /// Received containers, and how much of them was read.
    received: Vec<u8>,
    position: usize,
}

impl Connection {
    /// Introduces the computer on `commands`, and then on a second connection to the same port,
    /// which `open_events` makes.
    ///
    /// # Errors
    /// Fails if the camera refuses, or if a connection fails.
    pub fn open(
        mut commands: TcpStream,
        open_events: impl FnOnce() -> io::Result<TcpStream>,
        identity: &Identity,
    ) -> io::Result<Self> {
        prepare(&commands)?;
        let mut request = identity.id.to_vec();
        let name = identity.name.encode_utf16().chain([0]);
        request.extend(name.flat_map(u16::to_le_bytes));
        request.extend(VERSION.to_le_bytes());
        write(&mut commands, INIT_COMMAND_REQUEST, &request)?;
        let answer = expect(&mut commands, INIT_COMMAND_ACK)?;
        let number = answer.get(..4).ok_or_else(|| invalid("short greeting"))?;

        let mut events = open_events()?;
        prepare(&events)?;
        write(&mut events, INIT_EVENT_REQUEST, number)?;
        expect(&mut events, INIT_EVENT_ACK)?;
        events.set_read_timeout(None)?;
        let listener = events.try_clone()?;
        thread::spawn(move || answer_probes(listener));
        Ok(Self {
            commands,
            events,
            pending: None,
            operation: 0,
            received: Vec::new(),
            position: 0,
        })
    }

    fn request(&mut self, command: &[u8], phase: u32) -> io::Result<()> {
        let mut payload = phase.to_le_bytes().to_vec();
        payload.extend(&command[6..]); // Code, transaction and parameters.
        write(&mut self.commands, OPERATION_REQUEST, &payload)
    }

    /// Reads one phase of the reply: all the data, or the response.
    fn reply(&mut self) -> io::Result<Vec<u8>> {
        let (kind, payload) = read(&mut self.commands)?;
        let mut fields = Reader::new(&payload);
        if kind == OPERATION_RESPONSE {
            let code = fields.u16().map_err(io::Error::other)?;
            let transaction = fields.u32().map_err(io::Error::other)?;
            return Ok(container(RESPONSE, code, transaction, &payload[6..]));
        }
        if kind != START_DATA {
            return Err(unexpected(kind));
        }
        let transaction = fields.u32().map_err(io::Error::other)?;
        let mut data = Vec::new();
        loop {
            let (kind, payload) = read(&mut self.commands)?;
            if kind != MORE_DATA && kind != END_DATA {
                return Err(unexpected(kind));
            }
            let part = payload.get(4..).ok_or_else(|| invalid("short data"))?;
            if payload[..4] != transaction.to_le_bytes() {
                return Err(invalid("data of another transaction"));
            }
            data.extend(part);
            if data.len() > MAX_REPLY {
                return Err(invalid("too much data"));
            }
            if kind == END_DATA {
                return Ok(container(DATA, self.operation, transaction, &data));
            }
        }
    }
}

impl Wire for Connection {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() < HEADER_LEN {
            return Err(invalid("short container"));
        }
        let kind = u16::from_le_bytes([bytes[4], bytes[5]]);
        match (kind, self.pending.take()) {
            (COMMAND, None) => {
                self.operation = u16::from_le_bytes([bytes[6], bytes[7]]);
                self.pending = Some(bytes.to_vec());
                Ok(())
            }
            (DATA, Some(command)) => {
                self.request(&command, PHASE_OUT)?;
                let (transaction, data) = bytes[8..].split_at(4);
                let mut start = transaction.to_vec();
                start.extend((data.len() as u64).to_le_bytes());
                write(&mut self.commands, START_DATA, &start)?;
                write(&mut self.commands, END_DATA, &bytes[8..])
            }
            _ => Err(invalid("containers out of order")),
        }
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        if buffer.is_empty() {
            return Ok(()); // An empty payload. Nothing more arrives for it.
        }
        if let Some(command) = self.pending.take() {
            self.request(&command, PHASE_IN)?;
        }
        if self.position == self.received.len() {
            self.received = self.reply()?;
            self.position = 0;
        }
        let end = self.position + buffer.len();
        let bytes = self.received.get(self.position..end);
        buffer.copy_from_slice(bytes.ok_or(io::ErrorKind::UnexpectedEof)?);
        self.position = end;
        Ok(())
    }
}

impl Drop for Connection {
    /// Also ends the thread that listens for events.
    fn drop(&mut self) {
        for stream in [&self.commands, &self.events] {
            // It can be closed already.
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

fn prepare(stream: &TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))
}

/// Answers when the camera asks whether the computer is still there. Events are not needed,
/// because the properties say the same.
fn answer_probes(mut events: TcpStream) {
    while let Ok((kind, _)) = read(&mut events) {
        if kind == PROBE_REQUEST && write(&mut events, PROBE_RESPONSE, &[]).is_err() {
            return;
        }
    }
}

fn expect(stream: &mut impl Read, wanted: u32) -> io::Result<Vec<u8>> {
    match read(stream)? {
        (kind, payload) if kind == wanted => Ok(payload),
        (INIT_FAIL, _) => Err(io::Error::new(
            io::ErrorKind::ConnectionRefused,
            "the camera refused the connection",
        )),
        (kind, _) => Err(unexpected(kind)),
    }
}

fn read(stream: &mut impl Read) -> io::Result<(u32, Vec<u8>)> {
    let (mut length, mut kind) = ([0; 4], [0; 4]);
    stream.read_exact(&mut length)?;
    stream.read_exact(&mut kind)?;
    let length = usize::try_from(u32::from_le_bytes(length)).unwrap_or(usize::MAX);
    if !(PACKET_HEADER..=MAX_REPLY).contains(&length) {
        return Err(invalid("packet length"));
    }
    // Grows with what really arrives, whatever length was announced.
    let wanted = length - PACKET_HEADER;
    let mut payload = Vec::new();
    stream.take(wanted as u64).read_to_end(&mut payload)?;
    if payload.len() < wanted {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok((u32::from_le_bytes(kind), payload))
}

fn write(stream: &mut impl Write, kind: u32, payload: &[u8]) -> io::Result<()> {
    let length = u32::try_from(PACKET_HEADER + payload.len()).map_err(io::Error::other)?;
    let mut packet = length.to_le_bytes().to_vec();
    packet.extend(kind.to_le_bytes());
    packet.extend(payload);
    stream.write_all(&packet)
}

fn unexpected(kind: u32) -> io::Error {
    invalid(&format!("packet type {kind}"))
}

fn invalid(what: &str) -> io::Error {
    let message = format!("unexpected network data: {what}");
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests;
