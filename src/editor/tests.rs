use std::{cell::Cell, io, path::Path, time::Duration};

use super::{Editor, Observer, Report, Shoot};
use crate::{
    capture::Saved,
    fake::FakeCamera,
    history::History,
    ptp::{Result, Session, Value},
    sony,
};

const ISO: u16 = 0xD21E;
const SAVE_TO: u16 = 0xD222;

/// Runs `work` on an editor of a connected simulated camera.
fn edit<T>(
    camera: &mut FakeCamera,
    home: &Path,
    work: impl FnOnce(&mut Editor<'_, &mut FakeCamera>) -> Result<T>,
) -> Result<T> {
    let mut session = Session::open(camera)?;
    let info = session.device_info()?;
    let properties = sony::properties(&mut session)?;
    work(&mut Editor::new(&mut session, &info, &properties, home))
}

fn wanted(settings: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
    settings.iter().map(own).collect()
}

fn names(report: &Report) -> Vec<&str> {
    report.changes.iter().map(|c| c.name.as_str()).collect()
}

/// Remembers what it was told, and can fail.
#[derive(Default)]
struct Log {
    events: Vec<String>,

    fail_on_change: bool,
}

impl Observer for Log {
    fn changed(&mut self, report: &Report) -> io::Result<()> {
        self.events.push(format!("changed {:?}", names(report)));
        if self.fail_on_change {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }

    fn ready(&mut self) -> io::Result<()> {
        self.events.push("ready".to_owned());
        Ok(())
    }

    fn saved(&mut self, photo: &Saved) -> io::Result<()> {
        self.events.push(format!("saved {}", photo.bytes));
        Ok(())
    }
}

fn request(directory: &Path, count: u32) -> Shoot {
    Shoot {
        directory: directory.to_owned(),
        count,
        every: Duration::ZERO,
        with: Vec::new(),
        only_computer: false,
        pixel_shift: false,
    }
}

fn photo() -> Vec<(String, Vec<u8>)> {
    vec![("A.HIF".to_owned(), vec![1; 10])]
}

#[test]
fn a_change_lost_halfway_is_reported_and_recorded() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.disconnect_after = Some(3);
    let settings = wanted(&[("iso", "800"), ("aperture", "4")]);
    let report = edit(&mut camera, home.path(), |e| e.change(&settings, false))?;
    assert_eq!(names(&report), ["aperture"]);
    assert!(report.stopped.is_some());
    let entries = History::new(home.path()).entries()?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].changes, report.changes);
    assert!(report.result().is_err());
    Ok(())
}

#[test]
fn an_undo_lost_halfway_keeps_the_original_entry() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    let settings = wanted(&[("iso", "800"), ("aperture", "4")]);
    edit(&mut camera, home.path(), |e| e.change(&settings, false))?.result()?;
    let original = History::new(home.path()).entries()?;

    camera.disconnect_after = Some(camera.writes.len() + 3);
    let report = edit(&mut camera, home.path(), |e| e.undo(false))?;
    assert_eq!(names(&report), ["aperture"]);
    assert!(report.stopped.is_some());
    let entries = History::new(home.path()).entries()?;
    assert_eq!(entries[0], original[0]);
    assert_eq!(entries[1].changes, report.changes);
    Ok(())
}

#[test]
fn dry_runs_change_and_record_nothing() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    let settings = wanted(&[("iso", "800")]);
    edit(&mut camera, home.path(), |e| e.change(&settings, false))?.result()?;
    let (writes, history) = (camera.writes.len(), History::new(home.path()).entries()?);

    let report = edit(&mut camera, home.path(), |e| e.undo(true))?;
    assert_eq!(names(&report), ["iso"]);
    let other = wanted(&[("iso", "1600")]);
    let report = edit(&mut camera, home.path(), |e| e.change(&other, true))?;
    assert_eq!(names(&report), ["iso"]);
    assert_eq!(camera.writes.len(), writes);
    assert_eq!(camera.property(ISO).current, Value::Unsigned(800));
    assert_eq!(History::new(home.path()).entries()?, history);
    Ok(())
}

#[test]
fn photos_are_taken_until_stopped() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.exposures = vec![photo(), photo(), photo()].into();
    let mut log = Log::default();
    let presses = Cell::new(0);
    // Asked before each photo: the third answer stops.
    let stopped = || {
        presses.set(presses.get() + 1);
        presses.get() > 2
    };
    edit(&mut camera, home.path(), |e| {
        e.shoot(&request(home.path(), 3), &stopped, &mut log)
    })?;
    assert_eq!(
        log.events,
        ["changed [\"save-to\"]", "saved 10", "saved 10"]
    );
    Ok(())
}

#[test]
fn an_observer_can_stop_everything_before_a_photo_is_taken() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.exposures = vec![photo()].into();
    let mut log = Log {
        fail_on_change: true,
        ..Log::default()
    };
    let result = edit(&mut camera, home.path(), |e| {
        e.shoot(&request(home.path(), 1), &|| false, &mut log)
    });
    assert!(result.is_err());
    assert!(camera.controls.is_empty());
    assert_eq!(History::new(home.path()).entries()?.len(), 1, "undoable");
    Ok(())
}

#[test]
fn tethering_is_ready_only_after_the_cards_keep_photos() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.photos = photo().into();
    let mut log = Log::default();
    edit(&mut camera, home.path(), |e| {
        e.tether(home.path(), None, &|| true, &mut log)
    })?;
    assert_eq!(log.events, ["changed [\"save-to\"]", "ready", "saved 10"]);
    assert_eq!(camera.property(SAVE_TO).current, Value::Unsigned(0x11));

    camera.property(SAVE_TO).current = Value::Unsigned(1);
    camera.ignore = Some(SAVE_TO);
    let mut log = Log::default();
    let result = edit(&mut camera, home.path(), |e| {
        e.tether(home.path(), None, &|| true, &mut log)
    });
    assert!(result.is_err());
    assert_eq!(log.events, ["changed []"]);
    Ok(())
}

#[test]
fn waiting_for_the_next_photo_can_be_stopped() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.exposures = vec![photo(), photo()].into();
    let mut log = Log::default();
    let mut hourly = request(home.path(), 2);
    hourly.every = Duration::from_secs(3600);
    let asked = Cell::new(0);
    let stopped = || {
        asked.set(asked.get() + 1);
        asked.get() > 3
    };
    edit(&mut camera, home.path(), |e| {
        e.shoot(&hourly, &stopped, &mut log)
    })?;
    assert_eq!(log.events, ["changed [\"save-to\"]", "saved 10"]);
    Ok(())
}
