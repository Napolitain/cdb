//! Taking photos and copying them to the computer.
//!
//! Follows "Get a File Sequence" in Sony's "Camera Control PTP 3 Reference" (page 49)
//! and the shutter sequence of libgphoto2's `camera_sony_capture`.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use crate::{
    ptp::{Error, Reader, Result, Session, Value, Wire},
    safety::Button,
    sony::{self, Properties},
};

pub mod pixel_shift;

/// Handle of the oldest photo waiting to be copied.
const PHOTO: u32 = 0xFFFF_C001;
/// Property counting the waiting photos. They can be read only once `READY` is set;
/// libgphoto2 reports that asking earlier crashes some cameras.
const WAITING: u16 = 0xD215;
const READY: u128 = 0x8000;
const FOCUS_MODE: u16 = 0x500A;
/// Manual focus, normal and with the ring reversed.
const MANUAL_FOCUS: [u128; 2] = [1, 0x8007];
const FOCUS_STATE: u16 = 0xD213;
/// Focused or failed to focus, for single and continuous autofocus.
const FOCUS_DECIDED: [u128; 4] = [2, 3, 6, 7];
const SHUTTER_SPEED: u16 = 0xD20D;
/// How long to hold the shutter button while the camera focuses.
const FOCUS_TIME: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1000 });
/// How long a photo may take to arrive, besides its exposure.
const ARRIVAL_TIME: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 10_000 });
/// Pause between looks at the camera.
const LOOK_INTERVAL: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 100 });

/// A photo copied to the computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// Where it was written.
    pub path: PathBuf,
    /// Size in bytes.
    pub bytes: usize,
}

fn unsigned(properties: &Properties, code: u16) -> Option<u128> {
    match properties.get(code)?.current {
        Value::Unsigned(value) => Some(value),
        _ => None,
    }
}

/// Copies every photo that is ready into `directory`, and says whether others are
/// still being prepared.
///
/// # Errors
/// Fails if the connection does or a file cannot be written.
pub fn copy_ready<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    saved: &mut impl FnMut(Saved) -> io::Result<()>,
) -> Result<bool> {
    loop {
        let waiting = unsigned(&sony::properties(session)?, WAITING).unwrap_or(0);
        if waiting <= READY {
            return Ok((1..READY).contains(&waiting));
        }
        let info = session.read(0x1008, &[PHOTO])?;
        let (size, name) = describe(&info)?;
        let data = session.read(0x1009, &[PHOTO])?;
        if u32::try_from(data.len()) != Ok(size) {
            return Err(Error::Protocol(format!(
                "{name} has {} bytes instead of {size}",
                data.len()
            )));
        }
        let path = store(directory, &name, &data)?;
        saved(Saved {
            path,
            bytes: data.len(),
        })?;
    }
}

/// Reads the size and name from a PTP `ObjectInfo` dataset.
fn describe(info: &[u8]) -> Result<(u32, String)> {
    let mut fields = Reader::new(info);
    fields.take(8)?;
    let size = fields.u32()?;
    fields.take(40)?;
    Ok((size, fields.string()?))
}

/// Writes a photo without ever replacing a file: a taken name gets a number.
fn store(directory: &Path, name: &str, data: &[u8]) -> io::Result<PathBuf> {
    let valid = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.';
    let usable = name.chars().all(valid) && !name.starts_with('.') && !name.is_empty();
    let name = Path::new(if usable { name } else { "photo" });
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let mut number = 1;
    let (path, mut file) = loop {
        let mut path = directory.join(name);
        if number > 1 {
            path.set_file_name(format!("{stem}-{number}"));
            if let Some(extension) = name.extension() {
                path.set_extension(extension);
            }
        }
        match fs::File::create_new(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            file => break (path, file?),
        }
    };
    if let Err(error) = file.write_all(data).and_then(|()| file.sync_all()) {
        // Do not leave half a photo behind. The camera's cards still have it,
        // unless the person chose to save only to the computer.
        drop(fs::remove_file(&path));
        return Err(error);
    }
    Ok(path)
}

/// Presses and releases the shutter button, waiting for focus in between.
///
/// # Errors
/// Fails if the camera refuses or the connection fails.
pub fn press_shutter<W: Wire>(session: &mut Session<W>) -> Result<()> {
    let pressed = hold_shutter(session);
    // Always let go, or the camera would keep shooting.
    let released = session.press(Button::Shutter, false);
    let relaxed = session.press(Button::HalfShutter, false);
    pressed.and(released).and(relaxed)
}

fn hold_shutter<W: Wire>(session: &mut Session<W>) -> Result<()> {
    session.press(Button::HalfShutter, true)?;
    session.press(Button::Shutter, true)?;
    let start = Instant::now();
    loop {
        let properties = sony::properties(session)?;
        if can_release(&properties) || start.elapsed() >= FOCUS_TIME {
            return Ok(());
        }
        thread::sleep(LOOK_INTERVAL);
    }
}

/// Whether holding the shutter button longer would change nothing.
fn can_release(properties: &Properties) -> bool {
    let is_one_of =
        |code, values: &[u128]| unsigned(properties, code).is_some_and(|v| values.contains(&v));
    is_one_of(FOCUS_MODE, &MANUAL_FOCUS)
        || is_one_of(FOCUS_STATE, &FOCUS_DECIDED)
        || unsigned(properties, WAITING).is_some_and(|waiting| waiting > 0)
}

fn failure(message: &str) -> Error {
    Error::Io(io::Error::other(message.to_owned()))
}

/// How long to wait for a photo. Long exposure noise reduction takes as long as the
/// exposure itself.
fn patience(exposure: Duration) -> Duration {
    exposure * 2 + ARRIVAL_TIME
}

/// Takes a photo and copies it, with any others the camera makes along with it.
///
/// # Errors
/// Fails if the camera is set to bulb or Pixel Shift, takes no photo, or the copy fails.
pub fn shoot<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    saved: &mut impl FnMut(Saved) -> io::Result<()>,
) -> Result<()> {
    let properties = sony::properties(session)?;
    // This function would return after the first part of a burst.
    pixel_shift::expect(&properties, false)?;
    let exposure = exposure(&properties)
        .ok_or_else(|| failure("cannot shoot with an unknown or bulb exposure"))?;
    // Photos taken earlier come first, so they are not mistaken for this one.
    copy_ready(session, directory, saved)?;
    press_shutter(session)?;

    let limit = patience(exposure);
    let start = Instant::now();
    let mut count = 0;
    loop {
        let more = copy_ready(session, directory, &mut |photo| {
            count += 1;
            saved(photo)
        })?;
        if count > 0 && !more {
            return Ok(());
        }
        if start.elapsed() >= limit {
            return Err(failure(
                "the camera took no photo, probably because it could not focus: check the lens \
                 cap, or use `cdb set focus-mode=manual`",
            ));
        }
        thread::sleep(LOOK_INTERVAL);
    }
}

/// Takes `count` photos, `every` so often, until `stopped` says so.
///
/// # Errors
/// Fails as [`shoot`] does.
pub fn shoot_series<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    count: u32,
    every: Duration,
    stopped: &impl Fn() -> bool,
    saved: &mut impl FnMut(Saved) -> io::Result<()>,
) -> Result<()> {
    let start = Instant::now();
    for index in 0..count {
        let due = every * index;
        while start.elapsed() < due && !stopped() {
            thread::sleep(LOOK_INTERVAL.min(due.saturating_sub(start.elapsed())));
        }
        if stopped() {
            break;
        }
        shoot(session, directory, saved)?;
    }
    Ok(())
}

/// Copies new photos until `stopped` says so or the time is over. It looks at least once.
///
/// # Errors
/// Fails as [`copy_ready`] does.
pub fn copy_until<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    limit: Option<Duration>,
    stopped: &impl Fn() -> bool,
    saved: &mut impl FnMut(Saved) -> io::Result<()>,
) -> Result<()> {
    let start = Instant::now();
    loop {
        copy_ready(session, directory, saved)?;
        if limit.is_some_and(|limit| start.elapsed() >= limit) || stopped() {
            return Ok(());
        }
        thread::sleep(LOOK_INTERVAL);
    }
}

/// Exposure time, unless it is bulb or unreadable.
fn exposure(properties: &Properties) -> Option<Duration> {
    let raw = u32::try_from(unsigned(properties, SHUTTER_SPEED)?).ok()?;
    let (numerator, denominator) = (raw >> 16, raw & 0xFFFF);
    (numerator > 0 && denominator > 0)
        .then(|| Duration::from_secs_f64(f64::from(numerator) / f64::from(denominator)))
}

#[cfg(test)]
mod tests {
    use std::{io, path::Path, time::Duration};

    use super::{ARRIVAL_TIME, Saved, can_release, copy_ready, exposure, patience, shoot, store};
    use crate::{
        fake::FakeCamera,
        ptp::{Result, Session, Value},
        sony,
    };

    fn take(camera: &mut FakeCamera, directory: &Path) -> (Vec<String>, Result<()>) {
        let mut names = Vec::new();
        let result = Session::open(camera).and_then(|mut session| {
            shoot(&mut session, directory, &mut |photo: Saved| {
                let name = photo.path.file_name().unwrap_or_default();
                names.push(format!("{} {}", name.to_string_lossy(), photo.bytes));
                Ok(())
            })
        });
        (names, result)
    }

    fn photo(name: &str, size: usize) -> (String, Vec<u8>) {
        (name.to_owned(), vec![7; size])
    }

    const PRESS: [(u16, u16); 4] = [(0xD2C1, 2), (0xD2C2, 2), (0xD2C2, 1), (0xD2C1, 1)];

    #[test]
    fn a_photo_is_copied_once_it_is_ready() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let mut camera = FakeCamera::a7r5();
        // The simulated camera fails if asked before the photo is ready.
        camera.developing = 3;
        camera.exposures = vec![vec![photo("DSC1.HIF", 5), photo("DSC1.ARW", 9)]].into();
        let (names, result) = take(&mut camera, home.path());
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(names, ["DSC1.HIF 5", "DSC1.ARW 9"]);
        assert_eq!(camera.controls, PRESS);
        assert_eq!(std::fs::read(home.path().join("DSC1.HIF"))?, [7; 5]);
        Ok(())
    }

    #[test]
    fn earlier_photos_do_not_count_as_the_new_one() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let mut camera = FakeCamera::a7r5();
        camera.photos = vec![photo("OLD.HIF", 1)].into();
        camera.property(0xD20D).current = Value::Unsigned(0x0001_0064);
        let (names, result) = take(&mut camera, home.path());
        assert_eq!(names, ["OLD.HIF 1"]);
        let error = result.err().map(|error| error.to_string());
        assert!(error.is_some_and(|error| error.contains("took no photo")));
        Ok(())
    }

    #[test]
    fn the_shutter_is_released_when_pressing_fails() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let mut camera = FakeCamera::a7r5();
        camera.refuse_control = Some((0xD2C2, 2));
        let (names, result) = take(&mut camera, home.path());
        assert!(result.is_err() && names.is_empty());
        assert_eq!(camera.controls, [PRESS[0], PRESS[2], PRESS[3]]);
        Ok(())
    }

    #[test]
    fn a_damaged_copy_is_not_saved() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let mut camera = FakeCamera::a7r5();
        camera.photos = vec![photo("A.HIF", 4)].into();
        camera.announced_size = Some(5);
        let result = Session::open(&mut camera)
            .and_then(|mut session| copy_ready(&mut session, home.path(), &mut |_| Ok(())));
        let error = result.err().map(|error| error.to_string());
        assert!(error.is_some_and(|error| error.contains("4 bytes instead of 5")));
        assert_eq!(home.path().read_dir()?.count(), 0);
        Ok(())
    }

    #[test]
    fn files_are_never_replaced_or_placed_elsewhere() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        for (name, expected) in [
            ("A.HIF", "A.HIF"),
            ("A.HIF", "A-2.HIF"),
            ("A.HIF", "A-3.HIF"),
            ("_DSC-1.HIF", "_DSC-1.HIF"),
            ("../B.HIF", "photo"),
            ("", "photo-2"),
            (".hidden", "photo-3"),
        ] {
            assert_eq!(store(home.path(), name, b"x")?, home.path().join(expected));
        }
        assert!(store(&home.path().join("missing"), "A.HIF", b"x").is_err());
        Ok(())
    }

    #[test]
    fn bulb_is_refused_before_pressing_anything() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let mut camera = FakeCamera::a7r5();
        camera.property(0xD20D).current = Value::Unsigned(0);
        assert!(take(&mut camera, home.path()).1.is_err());
        assert!(camera.controls.is_empty());

        let seconds = |raw| {
            let mut camera = FakeCamera::a7r5();
            camera.property(0xD20D).current = Value::Unsigned(raw);
            Session::open(&mut camera)
                .and_then(|mut session| sony::properties(&mut session))
                .ok()
                .and_then(|properties| exposure(&properties))
        };
        assert_eq!(seconds(0x001E_000A), Some(Duration::from_secs(3)));
        assert_eq!(seconds(0x0001_0004), Some(Duration::from_millis(250)));
        Ok(())
    }

    #[test]
    fn the_button_is_held_while_the_camera_searches_for_focus() {
        let release = |changes: &[(u16, u128)]| {
            let mut camera = FakeCamera::a7r5();
            for &(code, value) in [(0xD213, 1), (0x500A, 2)].iter().chain(changes) {
                camera.property(code).current = Value::Unsigned(value);
            }
            Session::open(&mut camera)
                .and_then(|mut session| sony::properties(&mut session))
                .is_ok_and(|properties| can_release(&properties))
        };
        assert!(!release(&[]));
        assert!(!release(&[(0xD213, 5)]), "still tracking");
        for (code, value) in [(0xD213, 2), (0xD213, 7), (0x500A, 1), (0x500A, 0x8007)] {
            assert!(release(&[(code, value)]), "{code:#06x} {value}");
        }
    }

    #[test]
    fn waiting_allows_for_the_exposure_and_its_noise_reduction() {
        let six = Duration::from_secs(6);
        assert_eq!(patience(six), Duration::from_secs(12) + ARRIVAL_TIME);
    }
}
