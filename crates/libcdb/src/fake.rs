//! Simulated Sony camera for tests.
//!
//! It speaks the real wire format and, with [`FakeCamera::a7r5`], starts from the
//! properties of a real A7R V (text values blanked). Tests can lock settings, make
//! one setting affect another, or make the camera misbehave.

use std::{collections::VecDeque, io, time::Duration};

use crate::{
    ptp::{Reader, Value, Wire},
    sony::{Choices, Properties, Property},
};

const A7R5: &[u8] = include_bytes!("../tests/fixtures/ilce-7rm5-4.00.bin");
const GENERAL_ERROR: u16 = 0x2002;
const INVALID_OBJECT: u16 = 0x2009;
/// What an A7R V set and locked while Pixel Shift was on: file format RAW, uncompressed,
/// electronic shutter, `SteadyShot` off, long exposure noise reduction off.
const PIXEL_SHIFT_FORCES: [(u16, u128); 5] = [
    (0xD253, 1),
    (0xD288, 5),
    (0xD0DF, 3),
    (0xD0D9, 1),
    (0xD15B, 1),
];

/// How many times faster than a real camera this one works.
const SPEED: u32 = 100;

/// Reaction to a property being written.
pub type Rule = fn(&mut FakeCamera, u16);

/// One shot of a Pixel Shift burst.
#[derive(Debug, Clone, Default)]
pub struct Shot {
    /// Property listings until it is taken.
    pub delay: usize,
    /// Files it makes.
    pub files: Vec<(String, Vec<u8>)>,
}

/// A camera held entirely in memory.
#[derive(Default)]
pub struct FakeCamera {
    /// Current properties.
    pub properties: Vec<Property>,
    /// Operation codes received, in order.
    pub requests: Vec<u16>,
    /// Properties written, in order.
    pub writes: Vec<(u16, Value)>,
    /// Operation to refuse, with its response code.
    pub refuse: Option<(u16, u16)>,
    /// Property whose writes are accepted but ignored.
    pub ignore: Option<u16>,
    /// Bytes to cut from the end of the property list.
    pub truncate: usize,
    /// Lose the connection after this many property writes.
    pub disconnect_after: Option<usize>,
    /// Side effects of writes.
    pub rules: Vec<Rule>,
    /// Values that change by themselves: one step after each property listing.
    pub script: VecDeque<Vec<(u16, Value)>>,
    /// Contents of the settings file.
    pub settings_file: Vec<u8>,
    /// Size announced for the settings file, if not the real one.
    pub announced_size: Option<u32>,
    /// Photos taken by each press of the shutter button.
    pub exposures: VecDeque<Vec<(String, Vec<u8>)>>,
    /// Shots that a press takes while Pixel Shift is on.
    pub burst: VecDeque<Shot>,
    /// Photos waiting to be copied.
    pub photos: VecDeque<(String, Vec<u8>)>,
    /// Property listings during which new photos are not ready yet.
    pub developing: usize,
    /// Property that unlocks after a number of property listings.
    pub unlock: Option<(u16, usize)>,
    /// Buttons moved, with 2 for down and 1 for up.
    pub controls: Vec<(u16, u16)>,
    /// Button movement to refuse.
    pub refuse_control: Option<(u16, u16)>,
    /// Whether a previous program left its session open.
    pub session_open: bool,
    /// Shots of the running burst that are still to come.
    running: VecDeque<Shot>,
    before_pixel_shift: Vec<Property>,
    output: Vec<u8>,
    position: usize,
    pending: Option<(u16, [u8; 4], u16)>,
}

impl FakeCamera {
    /// A camera in the state captured from a real A7R V.
    #[must_use]
    pub fn a7r5() -> Self {
        Self::new(Properties::decode(A7R5).map_or_else(|_| Vec::new(), |list| list.entries))
    }

    /// A camera with only these properties.
    #[must_use]
    pub fn new(properties: Vec<Property>) -> Self {
        Self {
            properties,
            ..Self::default()
        }
    }

    /// Finds a property that must exist.
    ///
    /// # Panics
    /// Panics if it does not, because the test is wrong then.
    pub fn property(&mut self, code: u16) -> &mut Property {
        let index = self.properties.iter().position(|p| p.code == code);
        let index = index.unwrap_or_else(|| panic!("fake camera has no property {code:#06x}"));
        &mut self.properties[index]
    }

    fn set(&mut self, code: u16, value: u128) {
        self.property(code).current = Value::Unsigned(value);
    }

    /// Switches Pixel Shift on, as the person does in the menu, and prepares a burst with
    /// one RAW file for each shot.
    pub fn pixel_shift_on(&mut self, shots: u16) {
        self.before_pixel_shift = self.properties.clone();
        self.set(0xD239, 1);
        for (code, value) in [(0xD23A, shots.into()), (0xD23B, 0xFFFF)] {
            self.set(code, value);
            self.property(code).enabled_flag = 1;
        }
        for (code, value) in PIXEL_SHIFT_FORCES {
            self.set(code, value);
            self.property(code).enabled_flag = 0;
        }
        self.burst = (1..=shots)
            .map(|number| Shot {
                delay: 1,
                files: vec![(format!("PS{number}.ARW"), vec![7; 9])],
            })
            .collect();
    }

    /// Switches it off again: everything it changed returns.
    pub fn pixel_shift_off(&mut self) {
        self.properties = std::mem::take(&mut self.before_pixel_shift);
        self.burst.clear();
    }

    /// Moves a running burst on by one property listing.
    fn advance_burst(&mut self) {
        let Some(shot) = self.running.front_mut() else {
            return;
        };
        if shot.delay > 1 {
            shot.delay -= 1;
            return;
        }
        let files = self.running.pop_front().unwrap_or_default().files;
        self.photos.extend(files);
        if self.running.is_empty() {
            self.set(0xD23C, 0);
        } else if let Value::Unsigned(number) = self.property(0xD23D).current {
            self.set(0xD23D, number + 1);
        }
    }

    fn press(&mut self) {
        let mode = self.properties.iter().find(|p| p.code == 0xD239);
        if mode.is_none_or(|mode| mode.current != Value::Unsigned(1)) {
            self.photos
                .extend(self.exposures.pop_front().unwrap_or_default());
            return;
        }
        self.running = std::mem::take(&mut self.burst);
        if !self.running.is_empty() {
            self.set(0xD23C, 1);
            self.set(0xD23D, 1);
        }
    }

    fn list(&self) -> Vec<u8> {
        let mut data = u32::try_from(self.properties.len())
            .unwrap_or(u32::MAX)
            .to_le_bytes()
            .to_vec();
        data.extend([0; 4]);
        for property in &self.properties {
            encode(property, &mut data);
        }
        data.truncate(data.len().saturating_sub(self.truncate));
        data
    }

    fn reply(&mut self, code: u16, id: [u8; 4], data: Option<&[u8]>, response: u16) {
        if let Some(data) = data {
            self.container(2, code, id, data);
        }
        self.container(3, response, id, &[]);
    }

    fn container(&mut self, kind: u16, code: u16, id: [u8; 4], payload: &[u8]) {
        let length = u32::try_from(payload.len() + 12).unwrap_or(u32::MAX);
        self.output.extend(length.to_le_bytes());
        self.output.extend(kind.to_le_bytes());
        self.output.extend(code.to_le_bytes());
        self.output.extend(id);
        self.output.extend(payload);
    }

    fn command(&mut self, code: u16, id: [u8; 4], parameters: &[u8]) {
        self.requests.push(code);
        let refused = self.refuse.filter(|(refused, _)| *refused == code);
        if code == 0x9205 || code == 0x9207 {
            let property = u16::from_le_bytes([parameters[0], parameters[1]]);
            self.pending = Some((code, id, property));
            return;
        }
        if let Some((_, response)) = refused {
            self.reply(code, id, None, response);
            return;
        }
        match code {
            0x1001 => self.reply(code, id, Some(&device_info()), 0x2001),
            0x1002 if self.session_open => self.reply(code, id, None, 0x201E),
            0x1003 => {
                self.session_open = false;
                self.reply(code, id, None, 0x2001);
            }
            0x9201 => self.reply(code, id, Some(&[0; 8]), 0x2001),
            0x9202 => {
                let info = [0x2C, 1, 1, 0, 0, 0, 0x1E, 0xD2, 1, 0, 0, 0, 0xC1, 0xD2];
                self.reply(code, id, Some(&info), 0x2001);
            }
            0x9209 => {
                self.advance_burst();
                self.announce_photos();
                if let Some((code, left)) = &mut self.unlock {
                    *left = left.saturating_sub(1);
                    let (code, ready) = (*code, *left == 0);
                    if ready {
                        self.property(code).enabled_flag = 1;
                    }
                }
                let list = self.list();
                self.reply(code, id, Some(&list), 0x2001);
                for (code, value) in self.script.pop_front().unwrap_or_default() {
                    self.property(code).current = value;
                }
            }
            0x1008 | 0x1009 if parameters.get(..4) == Some(&[1, 0xC0, 0xFF, 0xFF]) => {
                assert_eq!(self.developing, 0, "asked for a photo before it was ready");
                let Some((name, data)) = self.photos.front().cloned() else {
                    return self.reply(code, id, None, INVALID_OBJECT);
                };
                if code == 0x1008 {
                    let info = self.object_info(&name, data.len());
                    return self.reply(code, id, Some(&info), 0x2001);
                }
                self.photos.pop_front();
                self.reply(code, id, Some(&data), 0x2001);
            }
            0x1008 | 0x1009 if parameters.get(..4) != Some(&[4, 0xC0, 0xFF, 0xFF]) => {
                self.reply(code, id, None, INVALID_OBJECT);
            }
            0x1008 => {
                // A real A7R V leaves the name empty.
                let info = self.object_info("", self.settings_file.len());
                self.reply(code, id, Some(&info), 0x2001);
            }
            0x1009 => {
                let data = self.settings_file.clone();
                self.reply(code, id, Some(&data), 0x2001);
            }
            _ => self.reply(code, id, None, 0x2001),
        }
    }

    fn object_info(&self, name: &str, size: usize) -> Vec<u8> {
        let size = u32::try_from(size).unwrap_or(u32::MAX);
        let mut info = vec![0; 8];
        info.extend(self.announced_size.unwrap_or(size).to_le_bytes());
        info.extend([0; 40]);
        info.extend(text(name));
        info.extend([0; 3]); // No dates or keywords.
        info
    }

    /// Counts the waiting photos as a real camera does: the top bit means ready.
    fn announce_photos(&mut self) {
        let Some(index) = self.properties.iter().position(|p| p.code == 0xD215) else {
            return;
        };
        let count = self.photos.len() as u128;
        let ready = count > 0 && self.developing == 0;
        if count > 0 {
            self.developing = self.developing.saturating_sub(1);
        }
        self.properties[index].current = Value::Unsigned(count + if ready { 0x8000 } else { 0 });
    }

    fn control(&mut self, code: u16, payload: &[u8]) -> u16 {
        let movement = (code, u16::from_le_bytes([payload[0], payload[1]]));
        if self.refuse_control == Some(movement) {
            return GENERAL_ERROR;
        }
        self.controls.push(movement);
        if movement == (0xD2C2, 2) {
            self.press();
        }
        0x2001
    }

    /// Accepts a write only if a real camera would: writable, and a listed value.
    fn write(&mut self, code: u16, payload: &[u8]) -> u16 {
        if let Some((0x9205, response)) = self.refuse {
            return response;
        }
        let ignored = self.ignore == Some(code);
        let property = self.property(code);
        let Ok(value) = Reader::new(payload).value(property.datatype) else {
            return GENERAL_ERROR;
        };
        let listed = match &property.choices {
            Choices::List { settable, .. } => settable.contains(&value),
            Choices::Range { .. } | Choices::Unspecified => true,
        };
        if property.enabled_flag != 1 || !listed {
            return GENERAL_ERROR;
        }
        if !ignored {
            property.current = value.clone();
        }
        self.writes.push((code, value));
        for rule in self.rules.clone() {
            rule(self, code);
        }
        0x2001
    }
}

impl Wire for &mut FakeCamera {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self
            .disconnect_after
            .is_some_and(|limit| self.writes.len() >= limit)
        {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let kind = u16::from_le_bytes([bytes[4], bytes[5]]);
        let code = u16::from_le_bytes([bytes[6], bytes[7]]);
        let id = [bytes[8], bytes[9], bytes[10], bytes[11]];
        if kind == 1 {
            self.command(code, id, &bytes[12..]);
        } else if let Some((code, id, property)) = self.pending.take() {
            let response = if code == 0x9207 {
                self.control(property, &bytes[12..])
            } else {
                self.write(property, &bytes[12..])
            };
            self.reply(code, id, None, response);
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        let end = self.position + buffer.len();
        let bytes = self
            .output
            .get(self.position..end)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        buffer.copy_from_slice(bytes);
        self.position = end;
        Ok(())
    }

    fn scale(&self, duration: Duration) -> Duration {
        duration / SPEED
    }
}

fn encode(property: &Property, data: &mut Vec<u8>) {
    let datatype = property.datatype;
    let value = |value: &Value| match value {
        Value::Text(content) => text(content),
        value => value.encode(datatype).unwrap_or_default(),
    };
    data.extend(property.code.to_le_bytes());
    data.extend(datatype.to_le_bytes());
    data.extend([property.access_flag, property.enabled_flag]);
    data.extend(value(&property.default));
    data.extend(value(&property.current));
    match &property.choices {
        Choices::Unspecified => data.push(0),
        Choices::Range { min, max, step } => {
            data.push(1);
            data.extend([min, max, step].into_iter().flat_map(value));
        }
        Choices::List { settable, reported } => {
            data.push(2);
            for list in [settable, reported] {
                let count = u16::try_from(list.len()).unwrap_or(u16::MAX);
                data.extend(count.to_le_bytes());
                data.extend(list.iter().flat_map(value));
            }
        }
    }
}

fn text(value: &str) -> Vec<u8> {
    if value.is_empty() {
        return vec![0];
    }
    let units: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let mut bytes = vec![u8::try_from(units.len()).unwrap_or(u8::MAX)];
    bytes.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    bytes
}

fn device_info() -> Vec<u8> {
    let mut data = vec![0; 11]; // Versions, empty description, functional mode.
    data.extend([1, 0, 0, 0, 0x01, 0x10]); // One operation.
    data.extend([0; 16]); // Four empty lists.
    for value in ["Sony", "ILCE-7RM5", "4.00", "TEST-SERIAL"] {
        data.extend(text(value));
    }
    data
}
