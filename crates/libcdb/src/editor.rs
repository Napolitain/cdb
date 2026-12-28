//! What a front end does with an open camera: change settings and undo it, use
//! configuration files, and take photos.
//!
//! Nothing here prints. Front ends show each [`Report`] and photo as they like.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    capture::{self, Saved},
    config::Config,
    history::History,
    ptp::{DeviceInfo, Error, Result, Session, Wire},
    settings::{self, Change, Failure, Outcome},
    sony::Properties,
};

/// The setting for where photos go: the cards, the computer or both.
const SAVE_TO: &str = "save-to";

/// What a request to change settings did, or would do.
#[derive(Debug, Default)]
#[must_use = "changes can fail; see `Report::result`"]
pub struct Report {
    /// Changes the camera confirmed, or that a dry run would make.
    pub changes: Vec<Change>,
    /// Changes that did not happen.
    pub failed: Vec<Failure>,
    /// After a dry run, the names of the changes that the camera has locked now.
    pub locked: Vec<String>,
    /// The error that ended the work early, such as a lost connection.
    pub stopped: Option<Error>,
}

impl Report {
    /// Whether everything that was asked for happened.
    ///
    /// # Errors
    /// Fails with what ended the work early, or if a setting was not changed.
    pub fn result(self) -> Result<()> {
        match (self.stopped, self.failed.len()) {
            (Some(error), _) => Err(error),
            (None, 0) => Ok(()),
            (None, count) => Err(failure(format!("{count} settings were not changed"))),
        }
    }
}

/// Told what happens while photos are taken.
pub trait Observer {
    /// Settings were changed so that no photo is lost.
    ///
    /// # Errors
    /// An error stops the work before any photo is taken.
    fn changed(&mut self, report: &Report) -> io::Result<()>;

    /// Everything is prepared, and photos taken on the camera are copied from now on.
    ///
    /// # Errors
    /// An error stops the work.
    fn ready(&mut self) -> io::Result<()>;

    /// A photo was copied.
    ///
    /// # Errors
    /// An error stops the work.
    fn saved(&mut self, photo: &Saved) -> io::Result<()>;
}

/// Photos to take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shoot {
    /// Where to write them.
    pub directory: PathBuf,
    /// Number of times to press the shutter button.
    pub count: u32,
    /// Time from one press to the next.
    pub every: Duration,
    /// Settings for these photos only, put back afterwards.
    pub with: Vec<(String, String)>,
    /// Save nothing on the cards. A photo that fails to copy is lost.
    pub only_computer: bool,
    /// Take one whole Pixel Shift burst instead of `count` photos.
    pub pixel_shift: bool,
}

/// Compares or changes settings on an open camera, and takes photos with it.
pub struct Editor<'a, W> {
    session: &'a mut Session<W>,
    info: &'a DeviceInfo,
    properties: &'a Properties,
    history: History,
}

impl<'a, W: Wire> Editor<'a, W> {
    /// Uses a connected camera, with its current `properties`. Changes are recorded in `home`.
    #[must_use]
    pub fn new(
        session: &'a mut Session<W>,
        info: &'a DeviceInfo,
        properties: &'a Properties,
        home: &Path,
    ) -> Self {
        Self {
            session,
            info,
            properties,
            history: History::new(home),
        }
    }

    /// Changes settings and records it for [`Editor::undo`]. A dry run only compares.
    ///
    /// # Errors
    /// Fails if a setting is unknown or the history cannot be written. What the camera
    /// refused is in the report instead.
    pub fn change(&mut self, wanted: &[(String, String)], dry_run: bool) -> Result<Report> {
        let report = self.apply(wanted, dry_run)?;
        if !dry_run {
            self.history.record(&self.info.serial, &report.changes)?;
        }
        Ok(report)
    }

    /// Applies what differs, without recording it.
    fn apply(&mut self, wanted: &[(String, String)], dry_run: bool) -> Result<Report> {
        let changes = settings::plan(self.properties, wanted).map_err(failure)?;
        if dry_run || changes.is_empty() {
            return Ok(Report {
                locked: settings::locked(self.properties, &changes),
                changes,
                ..Report::default()
            });
        }
        let mut outcome = Outcome::default();
        let stopped = settings::apply(self.session, &changes, &mut outcome).err();
        Ok(Report {
            changes: outcome.applied,
            failed: outcome.failed,
            locked: Vec::new(),
            stopped,
        })
    }

    /// Takes back the last recorded changes to this camera. What could not be undone
    /// stays in the history, so it can be tried again.
    ///
    /// # Errors
    /// Fails if there is nothing to undo, or the history cannot be read or written.
    pub fn undo(&mut self, dry_run: bool) -> Result<Report> {
        let mut entries = self.history.entries()?;
        let index = entries
            .iter()
            .rposition(|entry| entry.serial == self.info.serial)
            .ok_or_else(|| failure("nothing to undo for this camera"))?;
        let wanted: Vec<_> = entries[index]
            .changes
            .iter()
            .map(|change| (change.name.clone(), change.from.clone()))
            .collect();
        let report = self.apply(&wanted, dry_run)?;
        if dry_run {
            return Ok(report);
        }
        if report.stopped.is_some() {
            // It is unknown what else happened, so this can be undone like any change.
            self.history.record(&self.info.serial, &report.changes)?;
            return Ok(report);
        }
        entries[index]
            .changes
            .retain(|change| report.failed.iter().any(|f| f.change.name == change.name));
        if entries[index].changes.is_empty() {
            entries.remove(index);
        }
        self.history.replace(&entries)?;
        Ok(report)
    }

    /// Writes the settings that can be changed now to a configuration file, limited to
    /// `only` if not empty. Returns how many.
    ///
    /// # Errors
    /// Fails if a name in `only` cannot be saved or the file cannot be written.
    pub fn save(&self, only: &[String], path: &Path) -> Result<usize> {
        let config = Config::capture(&self.info.model, self.properties, only)?;
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        fs::write(path, config.render())?;
        Ok(config.settings.len())
    }

    /// Changes the settings that differ from a configuration file.
    ///
    /// # Errors
    /// Fails if the file cannot be read or is for another camera model, or as
    /// [`Editor::change`] does.
    pub fn match_file(&mut self, path: &Path, dry_run: bool) -> Result<Report> {
        let config = Config::load(path)?;
        if config.camera != self.info.model {
            return Err(failure(format!(
                "{} is for {}, but this camera is {}",
                path.display(),
                config.camera,
                self.info.model
            )));
        }
        self.change(&config.settings, dry_run)
    }

    /// Makes sure photos go both to the cards and to the computer, so that a lost
    /// connection cannot lose one, and that the directory exists.
    fn prepare_photos(&mut self, directory: &Path, observer: &mut impl Observer) -> Result<()> {
        fs::create_dir_all(directory)?;
        if settings::current(self.properties, SAVE_TO).as_deref() == Some("both") {
            return Ok(());
        }
        let report = self.change(&[(SAVE_TO.to_owned(), "both".to_owned())], false)?;
        observer.changed(&report)?;
        report.result()
    }

    /// Takes photos and copies them, until `stopped` says so.
    ///
    /// # Errors
    /// Fails if the camera refuses, the connection fails, or a photo cannot be written.
    pub fn shoot(
        &mut self,
        request: &Shoot,
        stopped: &impl Fn() -> bool,
        observer: &mut impl Observer,
    ) -> Result<()> {
        // Checked again before each press, but this comes before any change.
        capture::pixel_shift::expect(self.properties, request.pixel_shift)?;
        let directory = &request.directory;
        let mut with = request.with.clone();
        if request.only_computer {
            if with.iter().any(|(name, _)| name == SAVE_TO) {
                return Err(failure("use either --only-computer or --with save-to"));
            }
            if settings::current(self.properties, SAVE_TO).as_deref() == Some("computer") {
                // This is what is put back afterwards, so that later photos are on the cards.
                self.prepare_photos(directory, observer)?;
            }
            fs::create_dir_all(directory)?;
            with.push((SAVE_TO.to_owned(), "computer".to_owned()));
        } else {
            self.prepare_photos(directory, observer)?;
        }
        let saved = &mut |photo: Saved| observer.saved(&photo);
        let mut take = |session: &mut Session<W>| {
            if request.pixel_shift {
                capture::pixel_shift::shoot(session, directory, stopped, saved)
            } else {
                let (count, every) = (request.count, request.every);
                capture::shoot_series(session, directory, count, every, stopped, saved)
            }
        };
        if with.is_empty() {
            take(self.session)
        } else {
            settings::during(self.session, &with, take)
        }
    }

    /// Copies photos taken on the camera, until `stopped` says so or the time is over.
    ///
    /// # Errors
    /// Fails if the camera refuses, the connection fails, or a photo cannot be written.
    pub fn tether(
        &mut self,
        directory: &Path,
        limit: Option<Duration>,
        stopped: &impl Fn() -> bool,
        observer: &mut impl Observer,
    ) -> Result<()> {
        self.prepare_photos(directory, observer)?;
        observer.ready()?;
        capture::copy_until(self.session, directory, limit, stopped, &mut |photo| {
            observer.saved(&photo)
        })
    }
}

fn failure(message: impl Into<String>) -> Error {
    Error::Io(io::Error::other(message.into()))
}

#[cfg(test)]
mod tests;
