//! Naming unknown properties together with the user.
//!
//! This only reads from the camera: the user changes settings on the camera itself,
//! and cdb looks at which property followed.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs, io,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use crate::{
    ptp::{Result, Session, Value, Wire},
    settings,
    sony::{self, Properties},
    watch,
};

/// Properties that change during this many looks, untouched, are ignored.
const SETTLING_LOOKS: u32 = 10;
const LOOK_INTERVAL: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 200 });

/// A name given by the user.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Entry {
    name: String,
    /// Raw values, as text, and their labels.
    values: BTreeMap<String, String>,
}

/// Names learned from the user, kept in `learned.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learned {
    path: PathBuf,
    entries: BTreeMap<u16, Entry>,
}

impl Learned {
    /// Loads the names stored in `directory`.
    ///
    /// # Errors
    /// Fails if the file cannot be read or is damaged.
    pub fn load(directory: &Path) -> io::Result<Self> {
        let path = directory.join("learned.toml");
        let text = match fs::read_to_string(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            text => text?,
        };
        let entries = parse(&text).ok_or_else(|| {
            let message = format!("{}: damaged file", path.display());
            io::Error::new(io::ErrorKind::InvalidData, message)
        })?;
        Ok(Self { path, entries })
    }

    fn save(&self) -> io::Result<()> {
        if let Some(directory) = self.path.parent() {
            fs::create_dir_all(directory)?;
        }
        let temporary = self.path.with_extension("tmp");
        fs::write(&temporary, render(&self.entries))?;
        fs::rename(&temporary, &self.path)
    }

    /// Best known name of a property: its setting name, a learned one, or its
    /// documented one.
    #[must_use]
    pub fn name(&self, code: u16) -> Option<&str> {
        settings::by_code(code)
            .map(|setting| setting.name)
            .or_else(|| Some(self.entries.get(&code)?.name.as_str()))
            .or_else(|| sony::property_name(code))
    }

    /// Describes a value of a property, falling back to the raw value.
    #[must_use]
    pub fn describe(&self, code: u16, value: &Value) -> String {
        if let Some(setting) = settings::by_code(code) {
            return setting.format(value);
        }
        let raw = value.to_string();
        let label = self
            .entries
            .get(&code)
            .and_then(|entry| entry.values.get(&raw))
            .cloned();
        label.unwrap_or(raw)
    }

    fn add(&mut self, code: u16, name: &str, labels: &[(&Value, &str)]) {
        let entry = self.entries.entry(code).or_default();
        name.clone_into(&mut entry.name);
        for (value, label) in labels {
            entry.values.insert(value.to_string(), (*label).to_owned());
        }
    }
}

fn parse(text: &str) -> Option<BTreeMap<u16, Entry>> {
    let table: toml::Table = text.parse().ok()?;
    table
        .iter()
        .map(|(code, entry)| {
            let code = u16::from_str_radix(code.strip_prefix("0x")?, 16).ok()?;
            let values = entry
                .get("values")?
                .as_table()?
                .iter()
                .map(|(raw, label)| Some((raw.clone(), label.as_str()?.to_owned())))
                .collect::<Option<_>>()?;
            let name = entry.get("name")?.as_str()?.to_owned();
            Some((code, Entry { name, values }))
        })
        .collect()
}

fn render(entries: &BTreeMap<u16, Entry>) -> String {
    let quote = |text: &str| toml::Value::from(text).to_string();
    let mut text = String::new();
    for (code, entry) in entries {
        // Writing to a string cannot fail.
        let _ = writeln!(text, "[{code:#06x}]\nname = {}", quote(&entry.name));
        let _ = writeln!(text, "\n[{code:#06x}.values]");
        for (raw, label) in &entry.values {
            // A JSON string is also a valid quoted TOML key.
            let _ = writeln!(text, "{} = {}", serde_json::json!(raw), quote(label));
        }
        text.push('\n');
    }
    text
}

/// Asks the user to change settings on the camera, and saves a name for each
/// property that follows.
///
/// # Errors
/// Fails if the connection, the terminal or the file does.
pub fn run<W: Wire>(
    session: &mut Session<W>,
    mut learned: Learned,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<()> {
    writeln!(out, "Leave the camera alone for a moment...")?;
    let noise = settle(session)?;
    writeln!(
        out,
        "Ignoring {} values that change by themselves.\n\
         Pick a setting in the camera's menu. Press Enter without text to finish.",
        noise.len()
    )?;
    while let Some(name) = ask("\nSetting name: ", input, out)? {
        let Some(value) = ask("Its value now: ", input, out)? else {
            continue;
        };
        learn_one(session, &mut learned, &noise, &name, value, input, out)?;
    }
    Ok(())
}

/// Follows one setting through as many values as the user wants.
fn learn_one<W: Wire>(
    session: &mut Session<W>,
    learned: &mut Learned,
    noise: &BTreeSet<u16>,
    name: &str,
    mut label: String,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<()> {
    let mut chosen = None;
    let mut before = sony::properties(session)?;
    let question = "Change it on the camera, then type the new value (Enter if done): ";
    while let Some(new_label) = ask(question, input, out)? {
        let after = sony::properties(session)?;
        let code = match chosen {
            Some(code) => Some(code),
            None => find(learned, noise, &before, &after, input, out)?,
        };
        let Some(code) = code else {
            continue; // Keep comparing with the original state.
        };
        if let (Some(old), Some(new)) = (before.get(code), after.get(code)) {
            if old.current == new.current {
                writeln!(out, "{code:#06x} did not change this time.")?;
                continue;
            }
            learned.add(
                code,
                name,
                &[(&old.current, &label), (&new.current, &new_label)],
            );
            learned.save()?;
            writeln!(
                out,
                "Saved: {code:#06x} is \"{name}\", {} = {label}, {} = {new_label}",
                old.current, new.current
            )?;
        }
        chosen = Some(code);
        before = after;
        label = new_label;
    }
    Ok(())
}

/// Finds the property that followed the user's change, asking if several did.
fn find(
    learned: &Learned,
    noise: &BTreeSet<u16>,
    before: &Properties,
    after: &Properties,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<Option<u16>> {
    let events: Vec<_> = watch::compare(before, after)
        .into_iter()
        .filter(|event| event.from != event.to && !noise.contains(&event.code))
        .collect();
    match &events[..] {
        [] => {
            writeln!(
                out,
                "Nothing changed: the camera may not report this setting."
            )?;
            return Ok(None);
        }
        [event] => return Ok(Some(event.code)),
        _ => {}
    }
    writeln!(out, "Several values changed:")?;
    for (index, event) in events.iter().enumerate() {
        writeln!(
            out,
            "  {}. {:#06x} {}: {} -> {}",
            index + 1,
            event.code,
            learned.name(event.code).unwrap_or("?"),
            event.from,
            event.to
        )?;
    }
    let answer = ask("Which one is it (Enter if unsure)? ", input, out)?;
    Ok(answer
        .and_then(|answer| answer.parse::<usize>().ok()?.checked_sub(1))
        .and_then(|index| events.get(index))
        .map(|event| event.code))
}

/// Finds the values that change without the user touching anything.
fn settle<W: Wire>(session: &mut Session<W>) -> Result<BTreeSet<u16>> {
    let mut noise = BTreeSet::new();
    let mut before = sony::properties(session)?;
    for _ in 0..SETTLING_LOOKS {
        thread::sleep(LOOK_INTERVAL);
        let after = sony::properties(session)?;
        noise.extend(watch::compare(&before, &after).iter().map(|e| e.code));
        before = after;
    }
    Ok(noise)
}

/// Asks a question. Returns `None` for an empty answer or the end of input.
fn ask(
    question: &str,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> io::Result<Option<String>> {
    write!(out, "{question}")?;
    out.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    let answer = answer.trim();
    Ok((!answer.is_empty()).then(|| answer.to_owned()))
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, fs, io, path::Path};

    use super::{Learned, SETTLING_LOOKS, run};
    use crate::{
        fake::FakeCamera,
        ptp::{Session, Value},
    };

    /// Camera whose values change at each look, once `learn` has settled.
    fn camera(steps: &[&[(u16, u128)]]) -> FakeCamera {
        let mut camera = FakeCamera::a7r5();
        let quiet = VecDeque::from(vec![Vec::new(); SETTLING_LOOKS as usize + 1]);
        camera.script = quiet;
        let step = |step: &&[(u16, u128)]| {
            step.iter()
                .map(|&(code, value)| (code, Value::Unsigned(value)))
                .collect()
        };
        camera.script.extend(steps.iter().map(step));
        camera
    }

    fn learn(home: &Path, camera: &mut FakeCamera, answers: &str) -> io::Result<String> {
        let mut out = Vec::new();
        let learned = Learned::load(home)?;
        Session::open(&mut *camera)
            .and_then(|mut session| run(&mut session, learned, &mut answers.as_bytes(), &mut out))
            .map_err(|error| io::Error::other(error.to_string()))?;
        assert!(camera.writes.is_empty(), "learning must not write");
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    #[test]
    fn a_property_is_named_with_each_value() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let mut camera = camera(&[&[(0xD150, 1)], &[(0xD150, 2)], &[]]);
        camera.property(0xD150).current = Value::Unsigned(3);
        let output = learn(
            home.path(),
            &mut camera,
            "USB \"power\"\non\noff\nauto\n\n\n",
        )?;
        assert!(output.contains("Saved: 0xd150 is \"USB \"power\"\", 3 = on, 1 = off"));

        let learned = Learned::load(home.path())?;
        assert_eq!(learned.name(0xD150), Some("USB \"power\""));
        for (raw, label) in [(3, "on"), (1, "off"), (2, "auto"), (9, "9")] {
            assert_eq!(learned.describe(0xD150, &Value::Unsigned(raw)), label);
        }
        assert_eq!(learned.name(0xD21E), Some("iso"));
        assert_eq!(learned.name(0xD21D), Some("Movie Recording State"));
        assert_eq!(learned.name(0x0001), None);
        Ok(())
    }

    #[test]
    fn the_user_decides_between_several_changes() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let steps: &[&[(u16, u128)]] = &[&[(0xD150, 1), (0xD1B8, 2)]];
        learn(home.path(), &mut camera(steps), "x\na\nb\n9\n\n\n")?;
        assert_eq!(Learned::load(home.path())?.entries.len(), 0);
        let output = learn(home.path(), &mut camera(steps), "x\na\nb\n1\n\n\n")?;
        assert!(output.contains("2. 0xd1b8 face-frame: 1 -> 2"));
        assert!(Learned::load(home.path())?.entries.contains_key(&0xD150));
        Ok(())
    }

    #[test]
    fn self_changing_values_are_ignored() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let mut camera = camera(&[&[(0xD20E, 7)]]);
        camera.script[2] = vec![(0xD20E, Value::Unsigned(3))];
        let output = learn(home.path(), &mut camera, "x\na\nb\n\n\n")?;
        assert!(output.contains("Ignoring 1 values"));
        assert!(output.contains("Nothing changed"));
        assert!(!home.path().join("learned.toml").exists());
        Ok(())
    }

    #[test]
    fn a_damaged_file_is_reported_and_kept() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        for text in [
            "[",
            "[iso]\nname = \"x\"\n[iso.values]",
            "[0xd150]\nname = \"x\"",
        ] {
            fs::write(home.path().join("learned.toml"), text)?;
            assert!(Learned::load(home.path()).is_err(), "{text}");
        }
        fs::remove_file(home.path().join("learned.toml"))?;
        fs::create_dir(home.path().join("learned.toml"))?;
        assert!(Learned::load(home.path()).is_err(), "unreadable");
        Ok(())
    }
}
