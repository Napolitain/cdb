//! Cameras that a person has trusted, kept in `wifi.toml`. Passwords are not in there.

use std::{fs, io, path::Path};

use toml::{Table, Value};

const FILE: &str = "wifi.toml";

/// A camera that was trusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    /// Fingerprint of its key.
    pub fingerprint: String,
    /// User name for it.
    pub user: String,
}

/// The camera that was trusted at `address`, if any.
///
/// # Errors
/// Fails if the file cannot be read or is damaged.
pub fn load(home: &Path, address: &str) -> io::Result<Option<Known>> {
    let all = read(home)?;
    let Some(entry) = all.get(address) else {
        return Ok(None);
    };
    let field = |name: &str| {
        let value = entry.get(name).and_then(Value::as_str);
        value.map(ToOwned::to_owned).ok_or_else(|| {
            let message = format!("{FILE} has no {name} for {address}");
            io::Error::new(io::ErrorKind::InvalidData, message)
        })
    };
    Ok(Some(Known {
        fingerprint: field("fingerprint")?,
        user: field("user")?,
    }))
}

/// Remembers the camera at `address`.
///
/// # Errors
/// Fails if the file cannot be read or written.
pub fn save(home: &Path, address: &str, camera: &Known) -> io::Result<()> {
    let mut all = read(home)?;
    let entry = [("fingerprint", &camera.fingerprint), ("user", &camera.user)];
    let entry = entry.map(|(name, value)| (name.to_owned(), Value::String(value.clone())));
    all.insert(
        address.to_owned(),
        Value::Table(entry.into_iter().collect()),
    );
    fs::create_dir_all(home)?;
    fs::write(home.join(FILE), all.to_string())
}

fn read(home: &Path) -> io::Result<Table> {
    match fs::read_to_string(home.join(FILE)) {
        Ok(text) => text.parse().map_err(|error| {
            io::Error::new(io::ErrorKind::InvalidData, format!("{FILE}: {error}"))
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Table::new()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use super::{FILE, Known, load, save};

    #[test]
    fn trusted_cameras_are_remembered_by_address() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let home = home.path().join("new");
        let camera = |name: &str| Known {
            fingerprint: format!("SHA256:{name}"),
            user: name.to_owned(),
        };
        assert_eq!(load(&home, "192.168.1.5")?, None);
        save(&home, "192.168.1.5", &camera("a"))?;
        save(&home, "camera.local", &camera("b"))?;
        assert_eq!(load(&home, "192.168.1.5")?, Some(camera("a")));
        assert_eq!(load(&home, "camera.local")?, Some(camera("b")));
        assert_eq!(load(&home, "192.168.1.6")?, None);
        fs::write(home.join(FILE), "[\"192.168.1.5\"]\nuser = \"a\"\n")?;
        assert!(load(&home, "192.168.1.5").is_err());
        fs::write(home.join(FILE), "nonsense")?;
        assert!(load(&home, "192.168.1.5").is_err());
        Ok(())
    }
}
