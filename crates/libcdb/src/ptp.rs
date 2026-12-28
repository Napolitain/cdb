//! Generic PTP: datasets, USB containers and transactions.

use std::{fmt, io, thread, time::Duration};

use crate::safety::{Button, Operation, WritableProperty};

pub(crate) const HEADER_LEN: usize = 12;
/// Upper bound for one in-memory reply; larger transfers will need streaming.
pub(crate) const MAX_REPLY: usize = 512 * 1024 * 1024;
pub(crate) const COMMAND: u16 = 1;
pub(crate) const DATA: u16 = 2;
pub(crate) const RESPONSE: u16 = 3;
const RESPONSE_OK: u16 = 0x2001;
const SESSION_ALREADY_OPEN: u16 = 0x201E;
/// Sony `SDIO_SetExtDevicePropValue`, reachable only through a [`WritableProperty`].
const SET_PROPERTY: (u16, &str) = (0x9205, "Sony SDIO_SetExtDevicePropValue");
/// Presses buttons. Like writing, it is not in the allowlist of reading operations.
const CONTROL: (u16, &str) = (0x9207, "Sony SDIO_ControlDevice");

/// Failure while talking to a camera.
#[derive(Debug)]
pub enum Error {
    /// The connection failed.
    Io(io::Error),
    /// The camera sent something that does not follow the protocol.
    Protocol(String),
    /// The camera refused an operation.
    Refused {
        /// Name of the refused operation.
        operation: &'static str,
        /// PTP response code.
        code: u16,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Protocol(message) => write!(f, "unexpected camera data: {message}"),
            Self::Refused { operation, code } => {
                write!(f, "camera refused {operation} (response {code:#06x})")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Result of a camera operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Byte pipe to a camera.
pub trait Wire {
    /// Sends one complete container.
    ///
    /// # Errors
    /// Fails when the connection does.
    fn send(&mut self, bytes: &[u8]) -> io::Result<()>;

    /// Fills `buffer` with the next bytes from the camera.
    ///
    /// # Errors
    /// Fails when the connection does, or on timeout.
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<()>;

    /// How long to really wait for something that takes a camera `duration`. Only a
    /// simulated camera, which has no work to wait for, returns less.
    fn scale(&self, duration: Duration) -> Duration {
        duration
    }
}

/// An open PTP session.
#[derive(Debug)]
pub struct Session<W> {
    wire: W,
    next_transaction: u32,
}

impl<W: Wire> Session<W> {
    /// Opens a session over `wire`.
    ///
    /// # Errors
    /// Fails if the camera cannot be reached or refuses the session.
    pub fn open(wire: W) -> Result<Self> {
        let mut session = Self {
            wire,
            next_transaction: 0,
        };
        match session.read(0x1002, &[1]) {
            // An earlier program ended without closing its session.
            Err(Error::Refused {
                code: SESSION_ALREADY_OPEN,
                ..
            }) => {
                session.read(0x1003, &[])?;
                session.next_transaction = 0;
                session.read(0x1002, &[1])?;
            }
            result => {
                result?;
            }
        }
        Ok(session)
    }

    /// How long to wait for something that takes a real camera `duration`.
    pub(crate) fn scale(&self, duration: Duration) -> Duration {
        self.wire.scale(duration)
    }

    /// Gives the camera time to work.
    pub(crate) fn pause(&self, duration: Duration) {
        thread::sleep(self.scale(duration));
    }

    /// Closes the session.
    ///
    /// # Errors
    /// Fails if the camera cannot be reached or refuses.
    pub fn close(mut self) -> Result<()> {
        self.read(0x1003, &[]).map(drop)
    }

    /// Reads and decodes the camera's standard device information.
    ///
    /// # Errors
    /// Fails if the camera cannot be reached, refuses, or sends invalid data.
    pub fn device_info(&mut self) -> Result<DeviceInfo> {
        DeviceInfo::decode(&self.read(0x1001, &[])?)
    }

    /// Runs an allowlisted operation without outgoing data and returns its reply data.
    ///
    /// # Errors
    /// Fails if the operation is not allowlisted, the camera refuses it, or the
    /// connection fails.
    pub fn read(&mut self, code: u16, parameters: &[u32]) -> Result<Vec<u8>> {
        let operation = Operation::try_from(code)
            .map_err(|error| Error::Io(io::Error::new(io::ErrorKind::PermissionDenied, error)))?;
        self.transact(operation.code(), operation.name(), parameters, None)
    }

    /// Writes the encoded `value` to a property.
    ///
    /// # Errors
    /// Fails if Sony or the camera does not allow the value, or the connection fails.
    pub fn set_property(&mut self, property: WritableProperty, value: &[u8]) -> Result<()> {
        if !property.allows(value) {
            return Err(Error::Io(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("property {:#06x} may not get this value", property.code()),
            )));
        }
        let (code, name) = SET_PROPERTY;
        self.transact(code, name, &[u32::from(property.code())], Some(value))
            .map(drop)
    }

    /// Presses a button down or lets it go.
    ///
    /// # Errors
    /// Fails if the camera refuses or the connection fails.
    pub fn press(&mut self, button: Button, down: bool) -> Result<()> {
        let (code, name) = CONTROL;
        let value = if down { 2_u16 } else { 1 };
        let parameters = [u32::from(button.code())];
        self.transact(code, name, &parameters, Some(&value.to_le_bytes()))
            .map(drop)
    }

    fn transact(
        &mut self,
        code: u16,
        name: &'static str,
        parameters: &[u32],
        outgoing: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        let transaction = self.next_transaction;
        self.next_transaction = transaction.wrapping_add(1);
        let parameters: Vec<u8> = parameters.iter().flat_map(|p| p.to_le_bytes()).collect();
        self.wire
            .send(&container(COMMAND, code, transaction, &parameters))?;
        if let Some(outgoing) = outgoing {
            self.wire
                .send(&container(DATA, code, transaction, outgoing))?;
        }

        let mut data = Vec::new();
        let mut reply = self.receive(transaction)?;
        if reply.kind == DATA {
            if reply.code != code {
                return Err(Error::Protocol(format!(
                    "data for operation {:#06x} while running {code:#06x}",
                    reply.code
                )));
            }
            data = reply.payload;
            reply = self.receive(transaction)?;
        }
        match (reply.kind, reply.code) {
            (RESPONSE, RESPONSE_OK) => Ok(data),
            (RESPONSE, code) => Err(Error::Refused {
                operation: name,
                code,
            }),
            (kind, _) => Err(Error::Protocol(format!(
                "container type {kind} instead of a response"
            ))),
        }
    }

    fn receive(&mut self, transaction: u32) -> Result<Container> {
        let mut header = [0; HEADER_LEN];
        self.wire.receive(&mut header)?;
        let mut fields = Reader::new(&header);
        let length = usize::try_from(fields.u32()?).unwrap_or(usize::MAX);
        let (kind, code, id) = (fields.u16()?, fields.u16()?, fields.u32()?);
        if !(HEADER_LEN..=MAX_REPLY).contains(&length) {
            return Err(Error::Protocol(format!("container length {length}")));
        }
        if id != transaction {
            return Err(Error::Protocol(format!(
                "reply to transaction {id} instead of {transaction}"
            )));
        }
        let mut payload = vec![0; length - HEADER_LEN];
        self.wire.receive(&mut payload)?;
        Ok(Container {
            kind,
            code,
            payload,
        })
    }
}

struct Container {
    kind: u16,
    code: u16,
    payload: Vec<u8>,
}

pub(crate) fn container(kind: u16, code: u16, transaction: u32, payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(HEADER_LEN + payload.len()).unwrap_or(u32::MAX);
    let mut bytes = length.to_le_bytes().to_vec();
    bytes.extend(kind.to_le_bytes());
    bytes.extend(code.to_le_bytes());
    bytes.extend(transaction.to_le_bytes());
    bytes.extend(payload);
    bytes
}

/// Standard PTP device information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Supported operation codes.
    pub operations: Vec<u16>,
    /// Supported event codes.
    pub events: Vec<u16>,
    /// Supported standard property codes.
    pub properties: Vec<u16>,
    /// Manufacturer name.
    pub manufacturer: String,
    /// Model name.
    pub model: String,
    /// Firmware version as reported by the camera.
    pub version: String,
    /// Serial number.
    pub serial: String,
}

impl DeviceInfo {
    /// Decodes a `DeviceInfo` dataset.
    ///
    /// # Errors
    /// Fails if the dataset is truncated.
    pub fn decode(data: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        reader.take(8)?; // Standard version, vendor extension ID and version.
        reader.string()?;
        reader.u16()?; // Functional mode.
        let operations = reader.codes()?;
        let events = reader.codes()?;
        let properties = reader.codes()?;
        reader.codes()?; // Capture formats.
        reader.codes()?; // Image formats.
        Ok(Self {
            operations,
            events,
            properties,
            manufacturer: reader.string()?,
            model: reader.string()?,
            version: reader.string()?,
            serial: reader.string()?,
        })
    }
}

/// A PTP value of any data type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Unsigned integer.
    Unsigned(u128),
    /// Signed integer.
    Signed(i128),
    /// Text.
    Text(String),
    /// Array of integers.
    List(Vec<Self>),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsigned(value) => write!(f, "{value}"),
            Self::Signed(value) => write!(f, "{value}"),
            Self::Text(value) => write!(f, "{value:?}"),
            Self::List(values) => {
                write!(f, "[")?;
                for (index, value) in values.iter().enumerate() {
                    let separator = if index == 0 { "" } else { ", " };
                    write!(f, "{separator}{value}")?;
                }
                write!(f, "]")
            }
        }
    }
}

impl Value {
    /// Encodes the value as PTP data type `datatype`, or `None` if it does not fit.
    #[must_use]
    pub fn encode(&self, datatype: u16) -> Option<Vec<u8>> {
        if !(0x0001..=0x000A).contains(&datatype) {
            return None;
        }
        let size = 1 << ((datatype - 1) / 2);
        let bytes = match self {
            Self::Unsigned(value) => value.to_le_bytes(),
            Self::Signed(value) => value.to_le_bytes(),
            Self::Text(_) | Self::List(_) => return None,
        };
        let encoded = bytes[..size].to_vec();
        // Decoding again reveals a value that was too large or of the wrong sign.
        let same = Reader::new(&encoded).value(datatype).ok().as_ref() == Some(self);
        same.then_some(encoded)
    }
}

/// Little-endian reader over a PTP dataset.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Starts reading at the beginning of `data`.
    #[must_use]
    pub const fn new(data: &'a [u8]) -> Self {
        Self { rest: data }
    }

    /// Number of unread bytes.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.rest.len()
    }

    /// Takes the next `count` bytes.
    ///
    /// # Errors
    /// Fails if fewer bytes remain.
    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self.rest.split_at_checked(count).ok_or_else(|| {
            Error::Protocol(format!(
                "dataset ends early: needed {count} bytes, {} left",
                self.rest.len()
            ))
        })?;
        self.rest = rest;
        Ok(taken)
    }

    fn unsigned(&mut self, size: usize) -> Result<u128> {
        let bytes = self.take(size)?;
        Ok(bytes
            .iter()
            .rev()
            .fold(0, |value, &byte| (value << 8) | u128::from(byte)))
    }

    /// Reads a `UINT8`.
    ///
    /// # Errors
    /// Fails at the end of the dataset.
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    /// Reads a `UINT16`.
    ///
    /// # Errors
    /// Fails at the end of the dataset.
    pub fn u16(&mut self) -> Result<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    /// Reads a `UINT32`.
    ///
    /// # Errors
    /// Fails at the end of the dataset.
    pub fn u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Reads a counted array of codes.
    ///
    /// # Errors
    /// Fails if the array is truncated.
    pub fn codes(&mut self) -> Result<Vec<u16>> {
        let count = self.u32()?;
        (0..count).map(|_| self.u16()).collect()
    }

    /// Reads a counted UTF-16 string.
    ///
    /// # Errors
    /// Fails if the string is truncated.
    pub fn string(&mut self) -> Result<String> {
        let count = usize::from(self.u8()?);
        let units: Vec<u16> = self
            .take(count * 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_owned())
    }

    /// Reads a value of the PTP data type `datatype`.
    ///
    /// # Errors
    /// Fails if the type is unknown or the value is truncated.
    pub fn value(&mut self, datatype: u16) -> Result<Value> {
        match datatype {
            0xFFFF => self.string().map(Value::Text),
            0x4001..=0x400A => {
                let count = self.u32()?;
                (0..count)
                    .map(|_| self.value(datatype & 0xFF))
                    .collect::<Result<_>>()
                    .map(Value::List)
            }
            0x0001..=0x000A => {
                let size = 1 << ((datatype - 1) / 2);
                let value = self.unsigned(size)?;
                if datatype.is_multiple_of(2) {
                    return Ok(Value::Unsigned(value));
                }
                let shift = 128 - 8 * size;
                Ok(Value::Signed((value << shift).cast_signed() >> shift))
            }
            _ => Err(Error::Protocol(format!(
                "unknown data type {datatype:#06x}"
            ))),
        }
    }
}
