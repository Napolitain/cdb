//! Named camera settings: reading, explaining and changing them.

use std::{thread, time::Duration};

use crate::{
    ptp::{Result, Session, Value, Wire},
    safety::WritableProperty,
    sony::{self, Access, Choices, Properties, Property},
};

mod values;

use values::Labels;

/// Decides whether the camera or the computer controls the settings.
const PRIORITY: u16 = 0xD25A;
const COMPUTER: u8 = 1;
/// How often and how long to wait for the camera to report a change.
const CHECKS: u32 = 40;
const CHECK_INTERVAL: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 50 });

/// How a setting's raw value is presented.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Labels(Labels),
    /// Drive mode: labels plus exposure brackets.
    Drive,
    /// Hundredths of an f-number.
    Aperture,
    /// Numerator and denominator packed in 32 bits.
    Shutter,
    /// Sensitivity in the low 24 bits, all ones for automatic.
    Iso,
    /// Thousandths of an exposure value.
    Exposure,
    /// Plain number.
    Number,
}

/// A documented camera setting.
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// Name used on the command line and in configuration files.
    pub name: &'static str,
    /// Property code.
    pub code: u16,
    /// Whether it belongs in saved configurations.
    pub saved: bool,
    kind: Kind,
}

const fn setting(name: &'static str, code: u16, kind: Kind) -> Setting {
    Setting {
        name,
        code,
        saved: true,
        kind,
    }
}

/// Every known setting. A setting that decides whether others can be changed comes
/// before them, so this is also the order in which changes are applied.
pub const SETTINGS: &[Setting] = &[
    Setting {
        // The mode dial decides this again as soon as cdb disconnects.
        saved: false,
        ..setting("mode", 0x500E, Kind::Labels(values::MODE))
    },
    setting("file-format", 0xD253, Kind::Labels(values::FILE_FORMAT)),
    setting(
        "raw-compression",
        0xD288,
        Kind::Labels(values::RAW_COMPRESSION),
    ),
    setting("jpeg-quality", 0xD252, Kind::Labels(values::JPEG_QUALITY)),
    setting("image-size", 0xD203, Kind::Labels(values::IMAGE_SIZE)),
    setting("aspect-ratio", 0xD211, Kind::Labels(values::ASPECT_RATIO)),
    setting("silent", 0xD0DB, Kind::Labels(values::OFF_ON)),
    setting("shutter-type", 0xD0DF, Kind::Labels(values::SHUTTER_TYPE)),
    setting("drive", 0x5013, Kind::Drive),
    setting("flash", 0x500C, Kind::Labels(values::FLASH)),
    setting("aperture", 0x5007, Kind::Aperture),
    setting("shutter-speed", 0xD20D, Kind::Shutter),
    setting("iso", 0xD21E, Kind::Iso),
    setting("exposure-compensation", 0x5010, Kind::Exposure),
    setting("long-exposure-nr", 0xD15B, Kind::Labels(values::OFF_ON)),
    setting("high-iso-nr", 0xD15C, Kind::Labels(values::HIGH_ISO_NR)),
    setting("metering", 0x500B, Kind::Labels(values::METERING)),
    setting("white-balance", 0x5005, Kind::Labels(values::WHITE_BALANCE)),
    setting("color-temperature", 0xD20F, Kind::Number),
    setting(
        "picture-profile",
        0xD23F,
        Kind::Labels(values::PICTURE_PROFILE),
    ),
    setting("creative-look", 0xD0FA, Kind::Labels(values::CREATIVE_LOOK)),
    setting("focus-mode", 0x500A, Kind::Labels(values::FOCUS_MODE)),
    setting("focus-area", 0xD22C, Kind::Labels(values::FOCUS_AREA)),
    setting("pre-af", 0xD1AF, Kind::Labels(values::OFF_ON)),
    setting("subject-detection", 0xD157, Kind::Labels(values::OFF_ON)),
    setting("subject", 0xD158, Kind::Labels(values::SUBJECT)),
    setting("eye", 0xD159, Kind::Labels(values::EYE)),
    setting("face-frame", 0xD1B8, Kind::Labels(values::OFF_ON)),
    setting("steadyshot", 0xD0D9, Kind::Labels(values::OFF_ON)),
    setting("zoom-range", 0xD25F, Kind::Labels(values::ZOOM_RANGE)),
    setting("movie-format", 0xD241, Kind::Labels(values::MOVIE_FORMAT)),
    setting("movie-frame-rate", 0xD286, Kind::Labels(values::FRAME_RATE)),
    setting("movie-quality", 0xD242, Kind::Labels(values::MOVIE_QUALITY)),
    setting(
        "movie-steadyshot",
        0xD0DA,
        Kind::Labels(values::MOVIE_STEADYSHOT),
    ),
    setting("movie-audio", 0xD0D2, Kind::Labels(values::AUDIO)),
    Setting {
        saved: false,
        ..setting(
            "live-view-quality",
            0xD26A,
            Kind::Labels(values::LIVE_VIEW_QUALITY),
        )
    },
];

/// Finds a setting by name.
#[must_use]
pub fn find(name: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|setting| setting.name == name)
}

/// Finds a setting by property code.
#[must_use]
pub fn by_code(code: u16) -> Option<&'static Setting> {
    SETTINGS.iter().find(|setting| setting.code == code)
}

impl Setting {
    /// Describes `value`. A value without a documented meaning becomes `#` and its
    /// number, which is also accepted as input.
    #[must_use]
    pub fn format(&self, value: &Value) -> String {
        let number = match value {
            Value::Unsigned(number) => i64::try_from(*number).ok(),
            Value::Signed(number) => i64::try_from(*number).ok(),
            Value::Text(_) | Value::List(_) => None,
        };
        number.map_or_else(
            || value.to_string(),
            |number| {
                self.kind
                    .describe(number)
                    .unwrap_or_else(|| format!("#{number}"))
            },
        )
    }

    /// The values the camera accepts now, or could report if it accepts none now.
    #[must_use]
    pub fn choices(&self, property: &Property) -> Vec<String> {
        match &property.choices {
            Choices::Unspecified => Vec::new(),
            Choices::Range { min, max, step } => vec![format!(
                "{} to {} in steps of {step}",
                self.format(min),
                self.format(max)
            )],
            Choices::List { settable, reported } => {
                let values = if settable.is_empty() {
                    reported
                } else {
                    settable
                };
                values.iter().map(|value| self.format(value)).collect()
            }
        }
    }

    /// Whether `text` describes the same value as `label`.
    fn same(&self, text: &str, label: &str) -> bool {
        let (text, label) = (self.kind.simplify(text), self.kind.simplify(label));
        text == label
            || matches!(
                (text.parse::<f64>(), label.parse::<f64>()),
                (Ok(a), Ok(b)) if (a - b).abs() < 1e-6
            )
    }

    /// Finds the raw value that `text` describes among those the camera accepts now.
    fn parse(&self, text: &str, property: &Property) -> std::result::Result<Value, String> {
        match &property.choices {
            Choices::List { settable, .. } => settable
                .iter()
                .find(|value| self.same(text, &self.format(value)))
                .cloned()
                .ok_or_else(|| {
                    format!(
                        "\"{text}\" is not available now; see `cdb explain {}`",
                        self.name
                    )
                }),
            Choices::Range { min, max, step } => {
                let (Value::Unsigned(min), Value::Unsigned(max), Value::Unsigned(step)) =
                    (min, max, step)
                else {
                    return Err("this kind of range is not supported".to_owned());
                };
                self.kind
                    .simplify(text)
                    .parse()
                    .ok()
                    .filter(|value| (min..=max).contains(&value))
                    .filter(|value| *step == 0 || (value - min).is_multiple_of(*step))
                    .map(Value::Unsigned)
                    .ok_or_else(|| format!("must be {min} to {max} in steps of {step}"))
            }
            Choices::Unspecified => Err("the camera does not list any values".to_owned()),
        }
    }
}

impl Kind {
    fn describe(self, number: i64) -> Option<String> {
        let label = |labels: Labels| {
            labels
                .iter()
                .find(|(value, _)| i64::from(*value) == number)
                .map(|(_, label)| (*label).to_owned())
        };
        match self {
            Self::Labels(labels) => label(labels),
            Self::Drive => label(values::DRIVE)
                .filter(|label| !label.contains("bracket"))
                .or_else(|| bracket(number)),
            Self::Aperture => (number > 0).then(|| decimal(number, 100)),
            Self::Shutter => shutter(number),
            Self::Iso => iso(number),
            Self::Exposure => {
                let sign = if number > 0 { "+" } else { "" };
                Some(format!("{sign}{}", decimal(number, 1000)))
            }
            Self::Number => Some(number.to_string()),
        }
    }

    /// Removes optional decoration, so `f/2.8` equals `2.8` and `6s` equals `6`.
    fn simplify(self, text: &str) -> String {
        let text = text.trim().to_lowercase();
        let bare = match self {
            Self::Aperture => text.trim_start_matches(['f', '/']),
            Self::Shutter => text.trim_end_matches(['s', '"']),
            Self::Iso => text.trim_start_matches("iso").trim_start(),
            Self::Exposure => text
                .trim_end_matches("ev")
                .trim_end()
                .trim_start_matches('+'),
            Self::Number => text.trim_end_matches('k'),
            Self::Labels(_) | Self::Drive => return text.replace([' ', '_'], "-"),
        };
        bare.to_owned()
    }
}

/// Formats `number / scale` without trailing zeros.
fn decimal(number: i64, scale: i64) -> String {
    let sign = if number < 0 { "-" } else { "" };
    let (whole, rest) = (number.abs() / scale, number.abs() % scale);
    if rest == 0 {
        return format!("{sign}{whole}");
    }
    let digits = scale.ilog10() as usize;
    let fraction = format!("{rest:0digits$}");
    format!("{sign}{whole}.{}", fraction.trim_end_matches('0'))
}

fn shutter(number: i64) -> Option<String> {
    let (numerator, denominator) = (number >> 16, number & 0xFFFF);
    match (numerator, denominator) {
        (0, 0) => Some("bulb".to_owned()),
        (0, _) | (_, 0) => None,
        (1, _) if denominator > 1 => Some(format!("1/{denominator}")),
        (_, 1 | 10) => Some(format!("{}s", decimal(numerator, denominator))),
        _ => Some(format!("{numerator}/{denominator}")),
    }
}

fn iso(number: i64) -> Option<String> {
    let (value, flags) = (number & 0xFF_FFFF, number >> 24);
    match (value, flags) {
        (0xFF_FFFF, 0) => Some("auto".to_owned()),
        // 0x10 marks the extended range, which never repeats a normal value.
        (_, 0 | 0x10) => Some(value.to_string()),
        _ => None,
    }
}

/// Exposure brackets, as documented in libgphoto2's drive mode table: the digits of
/// `0x4_8NST` are the number of frames, the step, and whether it is continuous.
fn bracket(number: i64) -> Option<String> {
    if number >> 12 != 0x48 {
        return None;
    }
    let (frames, step, last) = (number >> 8 & 0xF, number >> 4 & 0xF, number & 0xF);
    let (step, continuous) = match (step, last) {
        (3 | 5 | 7, 6 | 7) => (format!("0.{step}"), last == 7),
        (1..=3, 0 | 1) => (step.to_string(), last == 1),
        _ => return None,
    };
    let kind = if continuous { "continuous" } else { "single" };
    (frames > 0).then(|| format!("bracket-{kind}-{step}ev-{frames}"))
}

/// A setting that differs from what is wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Setting name.
    pub name: String,
    /// Value on the camera.
    pub from: String,
    /// Wanted value.
    pub to: String,
}

/// A setting that could not be changed, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The change that was attempted.
    pub change: Change,
    /// Reason, for display.
    pub reason: String,
}

/// What happened to a set of changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Changes the camera confirmed.
    pub applied: Vec<Change>,
    /// Changes that did not happen.
    pub failed: Vec<Failure>,
}

/// Compares wanted values with the camera, in the order they should be applied.
///
/// # Errors
/// Fails if a setting is unknown or the camera does not have it.
pub fn plan(
    properties: &Properties,
    wanted: &[(String, String)],
) -> std::result::Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    for (name, _) in wanted {
        let setting = find(name)
            .ok_or_else(|| format!("unknown setting \"{name}\"; `cdb get` lists the known ones"))?;
        if properties.get(setting.code).is_none() {
            return Err(format!("this camera has no setting \"{name}\""));
        }
    }
    for setting in SETTINGS {
        // If a setting is given twice, the last value wins.
        let Some((name, to)) = wanted.iter().rev().find(|(name, _)| name == setting.name) else {
            continue;
        };
        let Some(property) = properties.get(setting.code) else {
            continue;
        };
        let from = setting.format(&property.current);
        if !setting.same(to, &from) {
            changes.push(Change {
                name: name.clone(),
                from,
                to: to.clone(),
            });
        }
    }
    Ok(changes)
}

enum Attempt {
    Applied,
    Locked,
    Rejected(String),
}

/// Applies `changes`, confirming each by reading it back.
///
/// A locked setting is retried after the others, because one change can unlock
/// another. `outcome` is kept up to date, so it is valid even after an error.
///
/// # Errors
/// Fails if the connection does.
pub fn apply<W: Wire>(
    session: &mut Session<W>,
    changes: &[Change],
    outcome: &mut Outcome,
) -> Result<()> {
    let previous = take_control(session)?;
    let result = apply_all(session, changes, outcome);
    let released = previous.map_or(Ok(()), |value| write_raw(session, PRIORITY, &[value]));
    result.and(released)
}

/// Lets the computer change settings. Returns the value to put back, if any.
fn take_control<W: Wire>(session: &mut Session<W>) -> Result<Option<u8>> {
    let properties = sony::properties(session)?;
    let previous = properties
        .get(PRIORITY)
        .filter(|property| property.access() == Access::Writable)
        .and_then(|property| property.current.encode(property.datatype))
        .and_then(|bytes| bytes.first().copied())
        .filter(|value| *value != COMPUTER);
    if previous.is_some() {
        write_raw(session, PRIORITY, &[COMPUTER])?;
        let wanted = Value::Unsigned(COMPUTER.into());
        await_value(session, PRIORITY, &wanted)?;
    }
    Ok(previous)
}

fn apply_all<W: Wire>(
    session: &mut Session<W>,
    changes: &[Change],
    outcome: &mut Outcome,
) -> Result<()> {
    let mut pending: Vec<&Change> = changes.iter().collect();
    loop {
        let mut locked = Vec::new();
        let before = pending.len();
        for change in pending {
            match attempt(session, change)? {
                Attempt::Applied => outcome.applied.push(change.clone()),
                Attempt::Locked => locked.push(change),
                Attempt::Rejected(reason) => outcome.failed.push(Failure {
                    change: change.clone(),
                    reason,
                }),
            }
        }
        pending = locked;
        if pending.is_empty() || pending.len() == before {
            break;
        }
    }
    outcome
        .failed
        .extend(pending.into_iter().map(|change| Failure {
            change: change.clone(),
            reason: "locked by the camera's current mode or another setting".to_owned(),
        }));
    verify(session, outcome)
}

fn attempt<W: Wire>(session: &mut Session<W>, change: &Change) -> Result<Attempt> {
    let properties = sony::properties(session)?;
    let known =
        find(&change.name).and_then(|setting| Some((setting, properties.get(setting.code)?)));
    let Some((setting, property)) = known else {
        return Ok(Attempt::Rejected("not available on this camera".to_owned()));
    };
    if setting.same(&change.to, &setting.format(&property.current)) {
        return Ok(Attempt::Applied); // Another change already caused it.
    }
    match property.access() {
        Access::Writable => {}
        Access::Locked => return Ok(Attempt::Locked),
        Access::ReadOnly => return Ok(Attempt::Rejected("read-only".to_owned())),
    }
    let value = match setting.parse(&change.to, property) {
        Ok(value) => value,
        Err(reason) => return Ok(Attempt::Rejected(reason)),
    };
    let Some(bytes) = value.encode(property.datatype) else {
        return Ok(Attempt::Rejected("cannot encode this value".to_owned()));
    };
    match write_raw(session, setting.code, &bytes) {
        Err(error @ crate::ptp::Error::Refused { .. }) => {
            return Ok(Attempt::Rejected(error.to_string()));
        }
        result => result?,
    }
    if await_value(session, setting.code, &value)? {
        Ok(Attempt::Applied)
    } else {
        Ok(Attempt::Rejected(
            "the camera accepted the change but did not make it".to_owned(),
        ))
    }
}

/// Moves changes that a later change has undone from applied to failed.
fn verify<W: Wire>(session: &mut Session<W>, outcome: &mut Outcome) -> Result<()> {
    let properties = sony::properties(session)?;
    let holds = |change: &Change| {
        find(&change.name)
            .and_then(|setting| {
                let property = properties.get(setting.code)?;
                Some(setting.same(&change.to, &setting.format(&property.current)))
            })
            .unwrap_or(false)
    };
    let (kept, lost) = std::mem::take(&mut outcome.applied)
        .into_iter()
        .partition(holds);
    outcome.applied = kept;
    outcome
        .failed
        .extend(Vec::into_iter(lost).map(|change| Failure {
            change,
            reason: "changed back by another setting".to_owned(),
        }));
    Ok(())
}

fn write_raw<W: Wire>(session: &mut Session<W>, code: u16, bytes: &[u8]) -> Result<()> {
    let property = WritableProperty::try_from(code)
        .map_err(|error| crate::ptp::Error::Protocol(error.to_string()))?;
    session.set_property(property, bytes)
}

fn await_value<W: Wire>(session: &mut Session<W>, code: u16, wanted: &Value) -> Result<bool> {
    for _ in 0..CHECKS {
        let properties = sony::properties(session)?;
        if properties
            .get(code)
            .is_some_and(|property| property.current == *wanted)
        {
            return Ok(true);
        }
        thread::sleep(CHECK_INTERVAL);
    }
    Ok(false)
}

#[cfg(test)]
mod tests;
