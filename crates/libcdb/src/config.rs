//! Configuration files: camera settings as plain, diffable TOML.

use std::{fmt::Write as _, fs, io, path::Path};

use crate::{
    settings::{self, SETTINGS},
    sony::{Access, Properties},
};

/// Settings read from or written to a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Camera model the settings came from.
    pub camera: String,
    /// Names and values, in the order of [`SETTINGS`].
    pub settings: Vec<(String, String)>,
}

impl Config {
    /// Captures the settings that can be changed now, limited to `only` if not empty.
    ///
    /// Locked settings are left out: restoring them would fail, and their values
    /// follow the scene or other settings.
    ///
    /// # Errors
    /// Fails if a name in `only` is unknown or cannot be saved now.
    pub fn capture(camera: &str, properties: &Properties, only: &[String]) -> io::Result<Self> {
        let mut captured = Vec::new();
        for setting in SETTINGS {
            let wanted = if only.is_empty() {
                setting.saved
            } else {
                only.iter().any(|name| name == setting.name)
            };
            let property = properties
                .get(setting.code)
                .filter(|property| property.access() == Access::Writable);
            if let (true, Some(property)) = (wanted, property) {
                captured.push((setting.name.to_owned(), setting.format(&property.current)));
            }
        }
        for name in only {
            if settings::find(name).is_none() {
                return Err(invalid(format!("unknown setting \"{name}\"")));
            }
            if !captured.iter().any(|(captured, _)| captured == name) {
                return Err(invalid(format!("\"{name}\" cannot be changed right now")));
            }
        }
        Ok(Self {
            camera: camera.to_owned(),
            settings: captured,
        })
    }

    /// Reads a configuration file.
    ///
    /// # Errors
    /// Fails if the file cannot be read or is not a valid configuration.
    pub fn load(path: &Path) -> io::Result<Self> {
        fs::read_to_string(path)
            .and_then(|text| Self::parse(&text))
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
    }

    /// Reads a configuration file's text.
    ///
    /// # Errors
    /// Fails if the text is not a valid configuration.
    pub fn parse(text: &str) -> io::Result<Self> {
        let table: toml::Table = text.parse().map_err(|error| invalid(format!("{error}")))?;
        let camera = table.get("camera").and_then(toml::Value::as_str);
        let entries = table.get("settings").and_then(toml::Value::as_table);
        let (Some(camera), Some(entries)) = (camera, entries) else {
            return Err(invalid(
                "a configuration needs `camera` and a [settings] section".to_owned(),
            ));
        };
        let settings = entries
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    toml::Value::String(text) => text.clone(),
                    toml::Value::Integer(number) => number.to_string(),
                    toml::Value::Float(number) => number.to_string(),
                    _ => return Err(invalid(format!("\"{name}\" must be text or a number"))),
                };
                Ok((name.clone(), value))
            })
            .collect::<io::Result<_>>()?;
        Ok(Self {
            camera: camera.to_owned(),
            settings,
        })
    }

    /// Renders the configuration file. The same settings always give the same text.
    #[must_use]
    pub fn render(&self) -> String {
        let quote = |text: &str| toml::Value::from(text).to_string();
        let mut text = format!("camera = {}\n\n[settings]\n", quote(&self.camera));
        for (name, value) in &self.settings {
            // Writing to a string cannot fail.
            let _ = writeln!(text, "{name} = {}", quote(value));
        }
        text
    }
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Config;

    #[test]
    fn numbers_and_text_are_accepted() -> std::io::Result<()> {
        let config = Config::parse("camera = \"X\"\n[settings]\niso = 800\naperture = 2.8\n")?;
        let expected = [("aperture", "2.8"), ("iso", "800")];
        let actual: Vec<_> = config
            .settings
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn incomplete_files_are_rejected() {
        for text in [
            "",
            "camera = \"X\"",
            "[settings]",
            "camera = \"X\"\n[settings]\niso = true",
        ] {
            assert!(Config::parse(text).is_err(), "{text}");
        }
    }

    proptest! {
        #[test]
        fn rendering_survives_any_text(camera in ".*", value in ".*") {
            let config = Config { camera, settings: vec![("iso".to_owned(), value)] };
            prop_assert_eq!(Config::parse(&config.render()).ok(), Some(config));
        }
    }
}
