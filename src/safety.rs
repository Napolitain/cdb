//! Allowlist deciding which PTP operations may ever reach a camera.
//!
//! Anything not listed here is refused, including operations whose effect is
//! unknown. Transports must accept only an [`Operation`], never a bare code, so
//! that no command (raw ones included) can bypass this check.
//!
//! Writing is separate: the only write operation is "set property", which is not
//! in the operation list and requires a [`WritableProperty`].

use std::fmt;

/// Operations that only connect or read, and their names.
const ALLOWED: &[(u16, &str)] = &[
    (0x1001, "GetDeviceInfo"),
    (0x1002, "OpenSession"),
    (0x1003, "CloseSession"),
    (0x1004, "GetStorageIDs"),
    (0x1005, "GetStorageInfo"),
    (0x1006, "GetNumObjects"),
    (0x1007, "GetObjectHandles"),
    (0x1008, "GetObjectInfo"),
    (0x1009, "GetObject"),
    (0x100A, "GetThumb"),
    (0x1014, "GetDevicePropDesc"),
    (0x1015, "GetDevicePropValue"),
    (0x101B, "GetPartialObject"),
    (0x9201, "Sony SDIO_Connect"),
    (0x9202, "Sony SDIO_GetExtDeviceInfo"),
    (0x9209, "Sony SDIO_GetAllExtDevicePropInfo"),
];

/// Properties that may be written. Each is a documented camera setting: names and
/// meanings agree between libgphoto2 (`ptp.h`, `config.c`) and darkgrade
/// (`sony-property-definitions.ts`), or Sony's "Camera Control PTP 3 Reference" lists
/// them as Get/Set for the ILCE-7RM5, with the page noted.
const WRITABLE: &[u16] = &[
    0x5005, // White balance
    0x5007, // Aperture
    0x500A, // Focus mode
    0x500B, // Metering mode
    0x500C, // Flash mode
    0x500E, // Exposure mode
    0x5010, // Exposure compensation
    0x5013, // Drive mode
    0xD0D2, // Movie audio recording
    0xD0D9, // SteadyShot (photo)
    0xD0DA, // SteadyShot (movie)
    0xD0DB, // Silent mode
    0xD0DF, // Shutter type
    0xD0FA, // Creative Look
    0xD157, // Subject recognition
    0xD158, // Recognition target
    0xD159, // Right/left eye
    0xD15B, // Long exposure noise reduction (Sony reference, pages 95 and 354)
    0xD15C, // High ISO noise reduction (Sony reference, pages 95 and 355)
    0xD1AF, // Pre-AF
    0xD1B8, // Face/eye frame display
    0xD203, // Image size
    0xD20D, // Shutter speed
    0xD20F, // Color temperature
    0xD211, // Aspect ratio
    0xD21E, // ISO
    0xD22C, // Focus area
    0xD23F, // Picture profile
    0xD241, // Movie file format
    0xD242, // Movie recording setting
    0xD252, // JPEG quality
    0xD253, // Still file format
    0xD25A, // Priority: whether the computer may change settings
    0xD25F, // Zoom range
    0xD26A, // Live view quality
    0xD286, // Movie frame rate
    0xD288, // RAW compression
];

/// A property that has passed the write allowlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WritableProperty(u16);

impl WritableProperty {
    /// Returns the property code.
    #[must_use]
    pub const fn code(self) -> u16 {
        self.0
    }
}

impl TryFrom<u16> for WritableProperty {
    type Error = ForbiddenProperty;

    fn try_from(code: u16) -> Result<Self, Self::Error> {
        if WRITABLE.contains(&code) {
            Ok(Self(code))
        } else {
            Err(ForbiddenProperty(code))
        }
    }
}

/// Error for a property that may not be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForbiddenProperty(pub u16);

impl fmt::Display for ForbiddenProperty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "property {:#06x} is not on the write allowlist", self.0)
    }
}

impl std::error::Error for ForbiddenProperty {}

/// A PTP operation that has passed the allowlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operation {
    code: u16,
    name: &'static str,
}

impl Operation {
    /// Returns the PTP operation code.
    #[must_use]
    pub const fn code(self) -> u16 {
        self.code
    }

    /// Returns the operation's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }
}

impl TryFrom<u16> for Operation {
    type Error = Forbidden;

    fn try_from(code: u16) -> Result<Self, Self::Error> {
        ALLOWED
            .iter()
            .find(|(allowed, _)| *allowed == code)
            .map(|&(code, name)| Self { code, name })
            .ok_or(Forbidden(code))
    }
}

/// Error for an operation code that is not on the allowlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forbidden(pub u16);

impl fmt::Display for Forbidden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PTP operation {:#06x} is not on the safety allowlist",
            self.0
        )
    }
}

impl std::error::Error for Forbidden {}
