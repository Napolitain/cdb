//! The bridge without `UniFFI` and USB, so it can be tested with the simulated camera.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use libcdb::{
    capture::{Saved, pixel_shift},
    editor::{self, Editor, Shoot},
    ptp::{DeviceInfo, Session, Wire},
    settings::SETTINGS,
    sony::{self, Access, Choices, Properties},
};

use crate::{Change, Observer, Report, Result, Setting};

/// A connected camera.
pub struct Remote<W> {
    session: Session<W>,
    info: DeviceInfo,
    home: PathBuf,
}

impl<W: Wire> Remote<W> {
    pub fn connect(wire: W, home: &Path) -> Result<Self> {
        let mut session = Session::open(wire)?;
        let info = session.device_info()?;
        sony::connect(&mut session)?;
        Ok(Self {
            session,
            info,
            home: home.to_owned(),
        })
    }

    pub fn model(&self) -> &str {
        &self.info.model
    }

    pub fn settings(&mut self) -> Result<Vec<Setting>> {
        let properties = sony::properties(&mut self.session)?;
        let known = SETTINGS.iter().filter_map(|setting| {
            let property = properties.get(setting.code)?;
            let choices = setting.choices(property);
            let (choices, range) = match property.choices {
                Choices::Range { .. } => (Vec::new(), choices.into_iter().next()),
                Choices::List { .. } | Choices::Unspecified => (choices, None),
            };
            Some(Setting {
                name: setting.name.to_owned(),
                value: setting.format(&property.current),
                writable: property.access() == Access::Writable,
                choices,
                range,
            })
        });
        Ok(known.collect())
    }

    pub fn change(&mut self, name: &str, value: &str) -> Result<Report> {
        let wanted = [(name.to_owned(), value.to_owned())];
        self.edit(|editor, _| Ok(editor.change(&wanted, false)?.into()))
    }

    pub fn undo(&mut self) -> Result<Report> {
        self.edit(|editor, _| Ok(editor.undo(false)?.into()))
    }

    pub fn shoot(&mut self, directory: &Path, observer: &dyn Observer) -> Result<()> {
        self.edit(|editor, properties| {
            let request = Shoot {
                directory: directory.to_owned(),
                count: 1,
                every: Duration::ZERO,
                with: Vec::new(),
                only_computer: false,
                pixel_shift: pixel_shift::expect(properties, true).is_ok(),
            };
            let stopped = || observer.stopped();
            Ok(editor.shoot(&request, &stopped, &mut Relay(observer))?)
        })
    }

    pub fn tether(&mut self, directory: &Path, observer: &dyn Observer) -> Result<()> {
        self.edit(|editor, _| {
            let stopped = || observer.stopped();
            Ok(editor.tether(directory, None, &stopped, &mut Relay(observer))?)
        })
    }

    pub fn disconnect(self) -> Result<()> {
        Ok(self.session.close()?)
    }

    /// Runs `work` with the current properties, which can have changed since the last call.
    fn edit<T>(
        &mut self,
        work: impl FnOnce(&mut Editor<'_, W>, &Properties) -> Result<T>,
    ) -> Result<T> {
        let properties = sony::properties(&mut self.session)?;
        let mut editor = Editor::new(&mut self.session, &self.info, &properties, &self.home);
        work(&mut editor, &properties)
    }
}

/// Passes what the library reports on to the app.
struct Relay<'a>(&'a dyn Observer);

impl editor::Observer for Relay<'_> {
    fn changed(&mut self, report: &editor::Report) -> io::Result<()> {
        self.0.changed(report.into()).map_err(io::Error::other)
    }

    fn ready(&mut self) -> io::Result<()> {
        self.0.ready().map_err(io::Error::other)
    }

    fn saved(&mut self, photo: &Saved) -> io::Result<()> {
        let path = photo.path.to_string_lossy().into_owned();
        let bytes = u64::try_from(photo.bytes).unwrap_or(u64::MAX);
        self.0.saved(path, bytes).map_err(io::Error::other)
    }
}

impl From<editor::Report> for Report {
    fn from(report: editor::Report) -> Self {
        Self::from(&report)
    }
}

impl From<&editor::Report> for Report {
    fn from(report: &editor::Report) -> Self {
        let convert = |change: &libcdb::settings::Change, problem| Change {
            name: change.name.clone(),
            from: change.from.clone(),
            to: change.to.clone(),
            problem,
        };
        let done = report.changes.iter().map(|change| convert(change, None));
        let failed = report.failed.iter();
        let failed = failed.map(|failed| convert(&failed.change, Some(failed.reason.clone())));
        Self {
            changes: done.chain(failed).collect(),
            stopped: report.stopped.as_ref().map(ToString::to_string),
        }
    }
}

#[cfg(test)]
mod tests;
