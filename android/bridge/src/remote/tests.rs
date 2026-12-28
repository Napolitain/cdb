use std::{fs, path::Path, sync::Mutex};

use libcdb::{fake::FakeCamera, ptp::Value};

use super::Remote;
use crate::{CameraError, Observer, Report, Result, Setting, simulated::Simulated};

/// Remembers what it was told. Stops or fails if asked to.
#[derive(Default)]
struct App {
    /// Photos after which to stop.
    enough: Option<usize>,
    events: Mutex<Vec<String>>,
    stop: bool,
    refuse: bool,
}

impl App {
    fn note(&self, event: String) -> Result<()> {
        if let Ok(mut events) = self.events.lock() {
            events.push(event);
        }
        if self.refuse {
            return Err(CameraError::Failed("no space".to_owned()));
        }
        Ok(())
    }

    fn events(self) -> Vec<String> {
        self.events.into_inner().unwrap_or_default()
    }
}

impl Observer for App {
    fn changed(&self, report: Report) -> Result<()> {
        self.note(format!(
            "{} -> {}",
            report.changes[0].name, report.changes[0].to
        ))
    }

    fn ready(&self) -> Result<()> {
        self.note("ready".to_owned())
    }

    fn saved(&self, path: String, bytes: u64) -> Result<()> {
        assert!(Path::new(&path).is_file());
        self.note(format!("saved {bytes}"))
    }

    fn stopped(&self) -> bool {
        let saved = |events: &Vec<String>| events.iter().filter(|e| e.starts_with("saved")).count();
        let saved = self.events.lock().map_or(0, |events| saved(&events));
        self.stop || self.enough.is_some_and(|enough| saved >= enough)
    }
}

fn find<'a>(settings: &'a [Setting], name: &str) -> Option<&'a Setting> {
    settings.iter().find(|setting| setting.name == name)
}

fn photo() -> Vec<(String, Vec<u8>)> {
    vec![("A.ARW".to_owned(), vec![1; 10])]
}

#[test]
fn settings_say_what_can_be_chosen() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    let mut remote = Remote::connect(&mut camera, home.path())?;
    assert_eq!(remote.model(), "ILCE-7RM5");
    let settings = remote.settings()?;
    let iso = find(&settings, "iso").filter(|iso| iso.writable);
    assert!(iso.is_some_and(|iso| iso.value == "auto" && iso.choices.contains(&"800".to_owned())));
    assert!(find(&settings, "shutter-speed").is_some_and(|speed| !speed.writable));
    let color = find(&settings, "color-temperature");
    assert!(color.is_some_and(|color| {
        color.choices.is_empty() && color.range.as_deref() == Some("2500 to 9900 in steps of 100")
    }));
    Ok(())
}

#[test]
fn changes_are_undone_and_problems_reported() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    let before = camera.properties.clone();
    let mut remote = Remote::connect(&mut camera, home.path())?;
    let report = remote.change("iso", "800")?;
    assert_eq!(
        (
            report.changes[0].from.as_str(),
            report.changes[0].to.as_str()
        ),
        ("auto", "800")
    );
    assert_eq!(report.changes[0].problem, None);
    assert_eq!(remote.undo()?.changes[0].to, "auto");
    assert!(remote.undo().is_err());
    assert!(remote.change("nope", "1").is_err());
    let locked = remote.change("shutter-speed", "1/250")?;
    assert!(locked.changes[0].problem.is_some());
    remote.disconnect()?;
    assert_eq!(camera.properties, before);
    assert_eq!(camera.requests.last(), Some(&0x1003));
    Ok(())
}

#[test]
fn a_photo_goes_to_the_cards_and_to_the_app() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.exposures = vec![photo()].into();
    let app = App::default();
    Remote::connect(&mut camera, home.path())?.shoot(&home.path().join("photos"), &app)?;
    assert_eq!(app.events(), ["save-to -> both", "saved 10"]);
    assert_eq!(camera.property(0xD222).current, Value::Unsigned(0x11));
    Ok(())
}

#[test]
fn a_pixel_shift_burst_is_taken_whole() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.pixel_shift_on(4);
    let app = App::default();
    Remote::connect(&mut camera, home.path())?.shoot(home.path(), &app)?;
    assert_eq!(app.events().iter().filter(|e| *e == "saved 9").count(), 4);
    Ok(())
}

#[test]
fn an_app_that_cannot_go_on_stops_before_the_photo() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.exposures = vec![photo()].into();
    let app = App {
        refuse: true,
        ..App::default()
    };
    let result = Remote::connect(&mut camera, home.path())?.shoot(home.path(), &app);
    assert!(result.is_err_and(|error| error.to_string().contains("no space")));
    assert!(camera.controls.is_empty());
    Ok(())
}

#[test]
fn tethering_copies_until_the_app_stops_it() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.photos = photo().into();
    let app = App {
        stop: true,
        ..App::default()
    };
    let photos = home.path().join("photos");
    Remote::connect(&mut camera, home.path())?.tether(&photos, &app)?;
    assert_eq!(app.events(), ["save-to -> both", "ready", "saved 10"]);
    assert_eq!(fs::read_dir(photos)?.count(), 1);
    assert!(camera.controls.is_empty());
    Ok(())
}

#[test]
fn the_simulated_camera_shoots_and_tethers_like_a_person_would() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut remote = Remote::connect(Simulated::default(), home.path())?;
    let shot = App::default();
    remote.shoot(&home.path().join("shot"), &shot)?;
    assert!(home.path().join("shot/SIM00001.JPG").is_file());
    let tethered = App {
        enough: Some(2),
        ..App::default()
    };
    remote.tether(&home.path().join("tethered"), &tethered)?;
    assert_eq!(fs::read_dir(home.path().join("tethered"))?.count(), 2);
    assert_eq!(tethered.events()[0], "ready");
    Ok(())
}
