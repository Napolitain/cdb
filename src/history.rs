//! Record of changes made by cdb, so they can be undone.

use std::{
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value as Json, json};

use crate::settings::Change;

/// Changes made by one command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Seconds since 1970.
    pub time: u64,
    /// Serial number of the camera.
    pub serial: String,
    /// Confirmed changes, in the order they were made.
    pub changes: Vec<Change>,
}

/// History file, one JSON entry per line.
#[derive(Debug, Clone)]
pub struct History {
    path: PathBuf,
}

impl History {
    /// Uses the history stored in `directory`.
    #[must_use]
    pub fn new(directory: &Path) -> Self {
        Self {
            path: directory.join("history.jsonl"),
        }
    }

    /// Reads all entries, oldest first.
    ///
    /// # Errors
    /// Fails if the file cannot be read or is damaged.
    pub fn entries(&self) -> io::Result<Vec<Entry>> {
        let text = match fs::read_to_string(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            text => text?,
        };
        text.lines()
            .enumerate()
            .map(|(index, line)| {
                decode(line).ok_or_else(|| {
                    let message = format!("{}:{}: damaged entry", self.path.display(), index + 1);
                    io::Error::new(io::ErrorKind::InvalidData, message)
                })
            })
            .collect()
    }

    /// Adds changes made now to the camera with this serial number.
    ///
    /// # Errors
    /// Fails if the file cannot be written.
    pub fn record(&self, serial: &str, changes: &[Change]) -> io::Result<()> {
        if changes.is_empty() {
            return Ok(());
        }
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        if let Some(directory) = self.path.parent() {
            fs::create_dir_all(directory)?;
        }
        let entry = Entry {
            time,
            serial: serial.to_owned(),
            changes: changes.to_vec(),
        };
        let mut file = fs::File::options()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "{}", encode(&entry))
    }

    /// Replaces the history, atomically.
    ///
    /// # Errors
    /// Fails if the file cannot be written.
    pub fn replace(&self, entries: &[Entry]) -> io::Result<()> {
        let mut text = Vec::new();
        for entry in entries {
            writeln!(text, "{}", encode(entry))?;
        }
        let temporary = self.path.with_extension("tmp");
        fs::write(&temporary, text)?;
        fs::rename(&temporary, &self.path)
    }
}

fn encode(entry: &Entry) -> Json {
    let changes: Vec<Json> = entry
        .changes
        .iter()
        .map(|change| json!({"name": change.name, "from": change.from, "to": change.to}))
        .collect();
    json!({"time": entry.time, "serial": entry.serial, "changes": changes})
}

fn decode(line: &str) -> Option<Entry> {
    let json: Json = serde_json::from_str(line).ok()?;
    let text = |json: &Json| json.as_str().map(str::to_owned);
    Some(Entry {
        time: json["time"].as_u64()?,
        serial: text(&json["serial"])?,
        changes: json["changes"]
            .as_array()?
            .iter()
            .map(|change| {
                Some(Change {
                    name: text(&change["name"])?,
                    from: text(&change["from"])?,
                    to: text(&change["to"])?,
                })
            })
            .collect::<Option<_>>()?,
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use super::History;

    #[test]
    fn missing_history_is_empty_but_unreadable_history_is_an_error() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let history = History::new(home.path());
        assert!(history.entries()?.is_empty());
        fs::create_dir(home.path().join("history.jsonl"))?;
        assert!(history.entries().is_err());
        Ok(())
    }

    #[test]
    fn damaged_history_names_the_line() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let good = r#"{"time":1,"serial":"S","changes":[]}"#;
        fs::write(home.path().join("history.jsonl"), format!("{good}\n{{}}\n"))?;
        let error = History::new(home.path()).entries().err();
        assert!(error.is_some_and(|error| error.to_string().contains(":2: damaged")));
        Ok(())
    }
}
