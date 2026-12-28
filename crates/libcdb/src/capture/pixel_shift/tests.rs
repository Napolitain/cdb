use std::{io, path::Path, time::Duration};

use super::{ARRIVAL_TIME, Burst, SHOT_TIME, Saved, shoot};
use crate::{
    capture,
    fake::{FakeCamera, Shot},
    ptp::{Result, Session, Value},
    sony::{self, Properties},
};

/// One press and release of the shutter button.
const PRESS: [(u16, u16); 4] = [(0xD2C1, 2), (0xD2C2, 2), (0xD2C2, 1), (0xD2C1, 1)];

fn camera(shots: u16) -> FakeCamera {
    let mut camera = FakeCamera::a7r5();
    camera.pixel_shift_on(shots);
    camera
}

/// With a short exposure, so that waiting in vain ends soon.
fn impatient(shots: u16) -> FakeCamera {
    let mut camera = camera(shots);
    camera.property(0xD20D).current = Value::Unsigned(0x0001_0019);
    camera
}

fn take_until(
    camera: &mut FakeCamera,
    directory: &Path,
    stopped: &impl Fn() -> bool,
) -> (Vec<String>, Result<()>) {
    let mut names = Vec::new();
    let result = Session::open(camera).and_then(|mut session| {
        shoot(&mut session, directory, stopped, &mut |photo: Saved| {
            let name = photo.path.file_name().unwrap_or_default();
            names.push(name.to_string_lossy().into_owned());
            Ok(())
        })
    });
    (names, result)
}

fn take(camera: &mut FakeCamera, directory: &Path) -> (Vec<String>, Result<()>) {
    take_until(camera, directory, &|| false)
}

fn message(result: Result<()>) -> String {
    result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

fn burst_names(shots: u16) -> Vec<String> {
    (1..=shots).map(|n| format!("PS{n}.ARW")).collect()
}

fn photo(name: &str) -> (String, Vec<u8>) {
    (name.to_owned(), vec![7; 5])
}

#[test]
fn a_whole_burst_is_copied_after_one_press() -> io::Result<()> {
    for shots in [1, 4, 16] {
        let home = tempfile::tempdir()?;
        let mut camera = camera(shots);
        let (names, result) = take(&mut camera, home.path());
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(names, burst_names(shots));
        assert_eq!(camera.controls, PRESS);
        assert_eq!(
            camera.property(0xD23D).current,
            Value::Unsigned(shots.into())
        );
    }
    Ok(())
}

#[test]
fn gaps_between_files_do_not_end_the_burst() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = camera(16);
    camera.developing = 4;
    for (index, shot) in camera.burst.iter_mut().enumerate() {
        shot.delay = 1 + index % 5 * 3;
    }
    let (names, result) = take(&mut camera, home.path());
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(names, burst_names(16));
    assert_eq!(camera.controls, PRESS);
    Ok(())
}

#[test]
fn the_burst_is_over_only_when_the_camera_says_so() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = camera(4);
    // The camera is busy for a while after the last file.
    camera.burst.push_back(Shot {
        delay: 9,
        files: Vec::new(),
    });
    let (names, result) = take(&mut camera, home.path());
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(names, burst_names(4));
    assert_eq!(camera.property(0xD23C).current, Value::Unsigned(0));
    Ok(())
}

#[test]
fn a_file_that_comes_after_the_last_shot_is_copied_too() -> io::Result<()> {
    // One of these makes it appear between the copying and the look at the status.
    for delay in 1..=4 {
        let home = tempfile::tempdir()?;
        let mut camera = camera(4);
        camera.burst.push_back(Shot {
            delay,
            files: vec![photo("LATE.HIF")],
        });
        let (names, result) = take(&mut camera, home.path());
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(names.last().map(String::as_str), Some("LATE.HIF"));
    }
    Ok(())
}

#[test]
fn slow_copying_does_not_use_up_the_time_to_wait() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = impatient(4);
    for shot in &mut camera.burst {
        shot.delay = 4; // Or all files would be copied before the time is looked at.
    }
    let mut limit = Duration::ZERO;
    let result = Session::open(&mut camera).and_then(|mut session| {
        let burst = Burst::read(&sony::properties(&mut session)?)?;
        limit = session.scale(burst.limit());
        shoot(&mut session, home.path(), &|| false, &mut |_| {
            std::thread::sleep(limit / 3);
            Ok(())
        })
    });
    assert!(result.is_ok(), "{result:?} after {limit:?}");
    Ok(())
}

#[test]
fn an_incomplete_burst_fails_and_is_not_repeated() -> io::Result<()> {
    for copied in [0, 3] {
        let home = tempfile::tempdir()?;
        let mut camera = impatient(16);
        camera.burst.truncate(copied);
        let (names, result) = take(&mut camera, home.path());
        assert_eq!(names.len(), copied);
        let error = message(result);
        assert!(
            error.contains(&format!("{copied} of 16 RAW files")),
            "{error}"
        );
        assert!(error.contains("sends nothing more"), "{error}");
        assert_eq!(camera.controls, PRESS);
    }
    Ok(())
}

#[test]
fn a_camera_that_never_finishes_is_reported() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = impatient(4);
    camera.burst.push_back(Shot {
        delay: usize::MAX,
        files: Vec::new(),
    });
    let error = message(take(&mut camera, home.path()).1);
    assert!(error.contains("4 of 4 RAW files"), "{error}");
    assert!(error.contains("still reports"), "{error}");
    Ok(())
}

#[test]
fn only_raw_files_count_as_shots() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = camera(4);
    for (index, shot) in camera.burst.iter_mut().enumerate() {
        shot.files.insert(0, photo(&format!("PS{index}.HIF")));
    }
    let (names, result) = take(&mut camera, home.path());
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(names.len(), 8);

    let mut camera = impatient(4);
    camera.burst.push_back(Shot {
        delay: 1,
        files: vec![photo("OTHER.ARW")],
    });
    let error = message(take(&mut camera, home.path()).1);
    assert!(error.contains("5 of 4 RAW files"), "{error}");
    Ok(())
}

#[test]
fn earlier_photos_are_copied_first_and_do_not_count() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = impatient(4);
    camera.photos = vec![photo("OLD1.ARW"), photo("OLD2.ARW")].into();
    camera.developing = 3;
    camera.burst.truncate(3);
    let (names, result) = take(&mut camera, home.path());
    assert_eq!(names[..2], ["OLD1.ARW", "OLD2.ARW"]);
    let error = message(result);
    assert!(error.contains("3 of 4 RAW files"), "{error}");
    Ok(())
}

#[test]
fn nothing_is_pressed_unless_a_burst_can_start() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let refuse = |camera: &mut FakeCamera, reason: &str| {
        let (_, result) = take(camera, home.path());
        let error = message(result);
        assert!(error.contains(reason), "{error}");
        assert!(camera.controls.is_empty(), "{reason}");
    };
    refuse(&mut FakeCamera::a7r5(), "Pixel Shift is off");
    for (code, value, reason) in [
        (0xD23C, 1, "already taking"),
        (0xD23A, 0, "number of Pixel Shift shots"),
        (0xD23B, 31, "interval"),
        (0xD20D, 0, "bulb"),
    ] {
        let mut camera = camera(4);
        camera.property(code).current = Value::Unsigned(value);
        refuse(&mut camera, reason);
    }
    let mut camera = impatient(4);
    camera.photos = vec![photo("OLD.ARW")].into();
    camera.developing = usize::MAX;
    refuse(&mut camera, "earlier photos");
    Ok(())
}

#[test]
fn an_ordinary_photo_is_refused_while_the_mode_is_on() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = camera(16);
    let result = Session::open(&mut camera)
        .and_then(|mut session| capture::shoot(&mut session, home.path(), &mut |_| Ok(())));
    assert!(message(result).contains("Pixel Shift is on"));
    assert!(camera.controls.is_empty());
    Ok(())
}

#[test]
fn the_shutter_is_released_when_the_burst_fails() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = camera(4);
    camera.refuse_control = Some((0xD2C2, 2));
    assert!(take(&mut camera, home.path()).1.is_err());
    assert_eq!(camera.controls, [PRESS[0], PRESS[2], PRESS[3]]);

    // A copy that fails in the middle says how far it came.
    let mut camera = self::camera(4);
    let result = Session::open(&mut camera).and_then(|mut session| {
        shoot(&mut session, home.path(), &|| false, &mut |photo| {
            if photo.path.ends_with("PS2.ARW") {
                return Err(io::Error::other("disk is full"));
            }
            Ok(())
        })
    });
    let error = message(result);
    assert!(
        error.contains("2 of 4") && error.contains("disk is full"),
        "{error}"
    );
    assert_eq!(camera.controls, PRESS);
    Ok(())
}

#[test]
fn the_person_can_give_up() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = camera(4);
    let error = message(take_until(&mut camera, home.path(), &|| true).1);
    assert!(error.contains("before pressing anything"), "{error}");
    assert!(camera.controls.is_empty());

    let looks = std::cell::Cell::new(0);
    let later = || {
        looks.set(looks.get() + 1);
        looks.get() > 1
    };
    camera.burst[1].delay = 1000;
    let error = message(take_until(&mut camera, home.path(), &later).1);
    assert!(
        error.contains("of 4") && error.contains("stopped"),
        "{error}"
    );
    assert_eq!(camera.controls, PRESS);
    Ok(())
}

#[test]
fn waiting_allows_for_exposure_interval_and_number_of_shots() {
    let read = |interval| {
        let mut camera = camera(16);
        camera.property(0xD20D).current = Value::Unsigned(0x0014_000A);
        camera.property(0xD23B).current = Value::Unsigned(interval);
        Session::open(&mut camera)
            .and_then(|mut session| sony::properties(&mut session))
            .and_then(|properties: Properties| Burst::read(&properties))
            .ok()
    };
    let seconds = Duration::from_secs;
    let timing = |interval| read(interval).map(|burst| (burst.limit(), burst.gap()));
    // Exposures of 2 s, counted twice.
    let shot = seconds(4) + SHOT_TIME;
    assert_eq!(
        timing(0xFFFF),
        Some((shot * 16 + ARRIVAL_TIME, seconds(4) + ARRIVAL_TIME))
    );
    assert_eq!(
        timing(30),
        Some((
            (shot + seconds(30)) * 16 + ARRIVAL_TIME,
            seconds(34) + ARRIVAL_TIME
        ))
    );
}
