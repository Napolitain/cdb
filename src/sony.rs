//! Sony's PTP extension ("Camera Control PTP"), read side only.

use std::{thread, time::Duration};

use crate::ptp::{Error, Reader, Result, Session, Value, Wire};

mod names;

/// Protocol version requested from the camera (3.00).
const PROTOCOL: u32 = 300;
const INFO_ATTEMPTS: u32 = 20;

/// What the camera announces during the Sony handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    /// Protocol version in hundredths: 300 is 3.00.
    pub protocol: u16,
    /// Codes of the properties it supports.
    pub properties: Vec<u16>,
    /// Codes of the controls (buttons and actions) it supports.
    pub controls: Vec<u16>,
}

impl Capabilities {
    fn decode(data: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        let protocol = reader.u16()?;
        let mut codes = || {
            if reader.remaining() == 0 {
                return Ok(Vec::new()); // Older cameras omit trailing lists.
            }
            reader.codes()
        };
        Ok(Self {
            protocol,
            properties: codes()?,
            controls: codes()?,
        })
    }
}

/// Performs the Sony handshake, which makes the camera report its properties.
///
/// # Errors
/// Fails if the camera cannot be reached, refuses, or sends invalid data.
pub fn connect<W: Wire>(session: &mut Session<W>) -> Result<Capabilities> {
    session.read(0x9201, &[1, 0, 0])?;
    session.read(0x9201, &[2, 0, 0])?;
    let mut data = session.read(0x9202, &[PROTOCOL, 1])?;
    // The reply can be empty until the camera is ready.
    for _ in 1..INFO_ATTEMPTS {
        if !data.is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
        data = session.read(0x9202, &[PROTOCOL, 1])?;
    }
    let capabilities = Capabilities::decode(&data)?;
    session.read(0x9201, &[3, 0, 0])?;
    Ok(capabilities)
}

/// Whether a property can be changed at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Can be changed now.
    Writable,
    /// Can be changed, but not in the camera's current state.
    Locked,
    /// Can only be read.
    ReadOnly,
}

impl Access {
    /// Short label for display.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Writable => "rw",
            Self::Locked => "locked",
            Self::ReadOnly => "ro",
        }
    }
}

/// Values a property accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choices {
    /// The camera does not say.
    Unspecified,
    /// A range with a step.
    Range {
        /// Lowest value.
        min: Value,
        /// Highest value.
        max: Value,
        /// Distance between values.
        step: Value,
    },
    /// An explicit list.
    List {
        /// Values that can be set now.
        settable: Vec<Value>,
        /// Values that can be reported, when the camera lists them separately.
        reported: Vec<Value>,
    },
}

/// One property as described by the camera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    /// Property code.
    pub code: u16,
    /// PTP data type.
    pub datatype: u16,
    /// Raw access flag.
    pub access_flag: u8,
    /// Raw enabled flag: 0 disabled, 1 enabled, 2 display only.
    pub enabled_flag: u8,
    /// Factory default.
    pub default: Value,
    /// Current value.
    pub current: Value,
    /// Accepted values.
    pub choices: Choices,
}

/// Documented name of property `code`, if known.
#[must_use]
pub fn property_name(code: u16) -> Option<&'static str> {
    names::property(code)
}

impl Property {
    /// Whether the property can be changed at the moment.
    #[must_use]
    pub const fn access(&self) -> Access {
        match (self.access_flag & 1, self.enabled_flag) {
            (0, _) => Access::ReadOnly,
            (_, 1) => Access::Writable,
            _ => Access::Locked,
        }
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self> {
        let code = reader.u16()?;
        let datatype = reader.u16()?;
        Ok(Self {
            code,
            datatype,
            access_flag: reader.u8()?,
            enabled_flag: reader.u8()?,
            default: reader.value(datatype)?,
            current: reader.value(datatype)?,
            choices: Choices::decode(reader, datatype)?,
        })
    }
}

impl Choices {
    fn decode(reader: &mut Reader<'_>, datatype: u16) -> Result<Self> {
        match reader.u8()? {
            0 => Ok(Self::Unspecified),
            1 => Ok(Self::Range {
                min: reader.value(datatype)?,
                max: reader.value(datatype)?,
                step: reader.value(datatype)?,
            }),
            2 => {
                let settable = Self::list(reader, datatype)?;
                // Cameras from 2020 on append a second list. Property codes start at
                // 0x5000, so a small number here is a count, not the next property.
                let second = reader.clone().u16().is_ok_and(|next| next < 0x200);
                let reported = if second {
                    Self::list(reader, datatype)?
                } else {
                    Vec::new()
                };
                Ok(Self::List { settable, reported })
            }
            form => Err(crate::ptp::Error::Protocol(format!(
                "unknown property form {form}"
            ))),
        }
    }

    fn list(reader: &mut Reader<'_>, datatype: u16) -> Result<Vec<Value>> {
        let count = reader.u16()?;
        (0..count).map(|_| reader.value(datatype)).collect()
    }
}

/// Properties decoded from the camera, and why decoding stopped if it did.
#[derive(Debug)]
pub struct Properties {
    /// Decoded properties, ordered by code.
    pub entries: Vec<Property>,
    /// Number of properties the camera announced.
    pub announced: u32,
    /// Set if the data could not be decoded to the end.
    pub problem: Option<String>,
}

impl Properties {
    /// Finds a property by code.
    #[must_use]
    pub fn get(&self, code: u16) -> Option<&Property> {
        self.entries
            .binary_search_by_key(&code, |property| property.code)
            .ok()
            .map(|index| &self.entries[index])
    }

    /// Decodes the reply to `SDIO_GetAllExtDevicePropInfo`, keeping what was
    /// decoded before any problem.
    ///
    /// # Errors
    /// Fails if even the header is missing.
    pub fn decode(data: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        let announced = reader.u32()?;
        reader.u32()?; // Reserved.
        let mut entries = Vec::new();
        let mut problem = None;
        for index in 0..announced {
            match Property::decode(&mut reader) {
                Ok(property) => entries.push(property),
                Err(error) => {
                    problem = Some(format!("property {} of {announced}: {error}", index + 1));
                    break;
                }
            }
        }
        if problem.is_none() && reader.remaining() > 0 {
            problem = Some(format!("{} bytes left over", reader.remaining()));
        }
        entries.sort_by_key(|property| property.code);
        Ok(Self {
            entries,
            announced,
            problem,
        })
    }
}

/// Object handle Sony reserves for the camera's settings file.
const SETTINGS_FILE: u32 = 0xFFFF_C004;
/// Property telling whether the settings file can be read: 1 means yes.
const SETTINGS_FILE_READY: u16 = 0xD271;

/// Reads the file that the camera's own "Save/Load Settings" menu makes, in Sony's
/// undocumented format. This changes nothing on the camera.
///
/// Follows "How to Get a Camera-Setting File" in Sony's "Camera Control PTP 3
/// Reference" (page 114).
///
/// # Errors
/// Fails if the camera cannot save its settings now, the connection fails, or the
/// file does not have the announced size.
pub fn settings_file<W: Wire>(
    session: &mut Session<W>,
    properties: &Properties,
) -> Result<Vec<u8>> {
    let ready = properties.get(SETTINGS_FILE_READY);
    if ready.is_none_or(|property| property.current != Value::Unsigned(1)) {
        return Err(Error::Protocol(
            "the camera cannot save its settings now".to_owned(),
        ));
    }
    let info = session.read(0x1008, &[SETTINGS_FILE])?;
    let mut fields = Reader::new(&info);
    // Storage, format and protection come before the size. The name is empty.
    fields.take(8)?;
    let size = fields.u32()?;
    let data = session.read(0x1009, &[SETTINGS_FILE])?;
    if data.is_empty() || u32::try_from(data.len()) != Ok(size) {
        return Err(Error::Protocol(format!(
            "settings file has {} bytes instead of {size}",
            data.len()
        )));
    }
    Ok(data)
}

/// Reads every property the camera reports. Requires [`connect`] first.
///
/// # Errors
/// Fails if the camera cannot be reached, refuses, or sends invalid data.
pub fn properties<W: Wire>(session: &mut Session<W>) -> Result<Properties> {
    // First parameter: everything, not only changes. Second: include extended
    // properties (0xE000 and up).
    Properties::decode(&session.read(0x9209, &[0, 1])?)
}
