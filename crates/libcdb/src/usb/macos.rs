//! Takes the camera from `ptpcamerad`, the service of macOS that opens every PTP camera so that
//! Photos and Image Capture can import from it. Only one program can use the camera at a time.
//!
//! The service is stopped, not disabled: macOS starts it again when something asks for it, so
//! there is nothing to put back.

use std::{io, process::Command, thread, time::Duration};

const DAEMON: &str = "/usr/libexec/ptpcamerad";
/// Programs that may be importing photos through the service.
const IMPORTERS: [&str; 2] = [
    "/Photos.app/Contents/MacOS/Photos",
    "/Image Capture.app/Contents/MacOS/Image Capture",
];
/// Tries after the first one. The service can come back and be faster.
const TRIES: usize = 20;
const PAUSE: Duration = Duration::from_millis(100);

/// Opens the camera interface, and stops the service whenever that is what prevents it.
pub fn take<T>(location: u32, interface: u8, open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut stopped = false;
    let free = || {
        let pid = holder(&interfaces()?, location, interface);
        let holder = pid.map(program).transpose()?;
        match next(holder.as_deref(), &programs()?, stopped) {
            Next::Stop => pid.map_or(Ok(()), stop)?,
            Next::Wait => {}
            Next::GiveUp => return Ok(false),
        }
        stopped = true;
        thread::sleep(PAUSE);
        Ok(true)
    };
    retry(open, free)
}

/// What to do about a camera that cannot be opened.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    /// Stop the program that holds it.
    Stop,
    /// Try again.
    Wait,
    GiveUp,
}

/// Decides from the path of the program that holds the camera, the running programs, and
/// whether the service was `stopped` before.
fn next(holder: Option<&str>, programs: &str, stopped: bool) -> Next {
    match holder {
        Some(DAEMON) if !importing(programs) => Next::Stop,
        // It takes a moment until the camera can be opened after the service is gone.
        None if stopped => Next::Wait,
        _ => Next::GiveUp,
    }
}

/// Calls `open` until it works, as long as `free` says that another try is worth it. The error
/// is always the one from `open`, which explains more.
fn retry<T>(
    mut open: impl FnMut() -> io::Result<T>,
    mut free: impl FnMut() -> io::Result<bool>,
) -> io::Result<T> {
    let mut result = open();
    for _ in 0..TRIES {
        if result.is_ok() || !free().unwrap_or(false) {
            break;
        }
        result = open();
    }
    result
}

/// Process that has the interface of the device at `location` open, from what `ioreg` prints.
fn holder(interfaces: &str, location: u32, interface: u8) -> Option<u32> {
    let value = |block: &str, key: &str| {
        let start = format!("\"{key}\" = ");
        block.lines().find_map(|line| {
            let (_, value) = line.split_once(&start)?;
            line.trim_start_matches([' ', '|'])
                .starts_with(&start)
                .then(|| value.trim().to_owned())
        })
    };
    let block = interfaces.split("+-o ").find(|block| {
        value(block, "locationID") == Some(location.to_string())
            && value(block, "bInterfaceNumber") == Some(interface.to_string())
    })?;
    let owner = value(block, "UsbExclusiveOwner")?;
    let (pid, _) = owner.strip_prefix("\"pid ")?.split_once(',')?;
    pid.parse().ok()
}

/// Whether one of the running programs may be importing photos.
fn importing(programs: &str) -> bool {
    let mut programs = programs.lines().map(str::trim_end);
    programs.any(|program| IMPORTERS.iter().any(|name| program.ends_with(name)))
}

fn interfaces() -> io::Result<String> {
    let arguments = ["-r", "-c", "IOUSBHostInterface", "-l", "-w0", "-d", "1"];
    output("/usr/sbin/ioreg", &arguments)
}

fn programs() -> io::Result<String> {
    output("/bin/ps", &["-axo", "comm="])
}

fn program(pid: u32) -> io::Result<String> {
    let path = output("/bin/ps", &["-o", "comm=", "-p", &pid.to_string()])?;
    Ok(path.trim_end().to_owned())
}

/// It ignores requests to end, so it is not asked.
fn stop(pid: u32) -> io::Result<()> {
    output("/bin/kill", &["-9", &pid.to_string()]).map(drop)
}

fn output(program: &str, arguments: &[&str]) -> io::Result<String> {
    let output = Command::new(program).args(arguments).output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!("{program} failed")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, io};

    use super::{
        DAEMON, Next, TRIES, holder, importing, interfaces, next, program, programs, retry,
    };

    const INTERFACES: &str = r#"+-o IOUSBHostInterface@1  <class IOUSBHostInterface, id 0x1>
    {
      "locationID" = 34603008
      "UsbExclusiveOwner" = "pid 682, usbsmartcardread"
      "bInterfaceNumber" = 0
    }

+-o IOUSBHostInterface@0  <class IOUSBHostInterface, id 0x2>
    {
      "USB Product Name" = "ILCE-7RM5"
      "locationID" = 17825792
      "Other" = {"UsbExclusiveOwner" = "pid 1, launchd"}
      "UsbExclusiveOwner" = "pid 53787, ptpcamerad"
      "bInterfaceNumber" = 0
    }

+-o IOUSBHostInterface@1  <class IOUSBHostInterface, id 0x3>
    {
      "locationID" = 17825792
      "UsbExclusiveOwner" = "AppleUserUSBHostHIDDevice"
      "bInterfaceNumber" = 1
    }
"#;

    #[test]
    fn the_holder_of_this_camera_is_found() {
        assert_eq!(holder(INTERFACES, 17_825_792, 0), Some(53787));
        assert_eq!(holder(INTERFACES, 34_603_008, 0), Some(682));
        // Held by the system itself, free, or not there.
        assert_eq!(holder(INTERFACES, 17_825_792, 1), None);
        assert_eq!(holder("", 17_825_792, 0), None);
        let free = INTERFACES.replace("\"UsbExclusiveOwner\" = \"pid 53787, ptpcamerad\"", "");
        assert_eq!(holder(&free, 17_825_792, 0), None);
    }

    #[test]
    fn an_open_photo_program_protects_the_service() {
        assert!(importing(
            "/sbin/launchd\n/System/Applications/Photos.app/Contents/MacOS/Photos\n"
        ));
        assert!(importing(
            "/System/Applications/Image Capture.app/Contents/MacOS/Image Capture"
        ));
        // Its widget runs all the time.
        assert!(!importing(
            "/System/Applications/Photos.app/Contents/PlugIns/PhotosReliveWidget.appex/Contents/MacOS/PhotosReliveWidget"
        ));
    }

    #[test]
    fn only_the_service_is_stopped_and_only_when_idle() {
        let importer = "/System/Applications/Photos.app/Contents/MacOS/Photos";
        assert_eq!(next(Some(DAEMON), "/sbin/launchd", false), Next::Stop);
        assert_eq!(next(Some(DAEMON), "/sbin/launchd", true), Next::Stop);
        assert_eq!(next(Some(DAEMON), importer, false), Next::GiveUp);
        assert_eq!(next(Some("/tmp/ptpcamerad"), "", true), Next::GiveUp);
        assert_eq!(next(None, "", true), Next::Wait);
        assert_eq!(next(None, "", false), Next::GiveUp);
    }

    #[test]
    fn opening_is_tried_again_only_while_that_helps() -> io::Result<()> {
        let opened = Cell::new(0);
        let open_at = |works: usize| {
            opened.set(0);
            let opened = &opened;
            move || {
                opened.set(opened.get() + 1);
                if opened.get() == works {
                    Ok(works)
                } else {
                    Err(io::Error::other(format!("busy {}", opened.get())))
                }
            }
        };
        assert_eq!(retry(open_at(1), || Err(io::Error::other("unused")))?, 1);
        assert_eq!(retry(open_at(3), || Ok(true))?, 3);
        let message = |result: io::Result<usize>| result.map_err(|error| error.to_string());
        assert_eq!(
            message(retry(open_at(3), || Ok(false))),
            Err("busy 1".into())
        );
        let broken = || Err(io::Error::other("no ioreg"));
        assert_eq!(message(retry(open_at(3), broken)), Err("busy 1".into()));
        assert!(retry(open_at(0), || Ok(true)).is_err());
        assert_eq!(opened.get(), TRIES + 1);
        Ok(())
    }

    #[test]
    fn the_tools_of_the_system_answer() -> io::Result<()> {
        interfaces()?; // Empty on a computer without USB devices.
        assert!(programs()?.contains("/sbin/launchd"));
        assert_eq!(program(1)?, "/sbin/launchd");
        Ok(())
    }
}
