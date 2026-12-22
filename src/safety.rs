//! Allowlist deciding which PTP operations may ever reach a camera.
//!
//! Anything not listed here is refused, including operations whose effect is
//! unknown. Transports must accept only an [`Operation`], never a bare code, so
//! that no command (raw ones included) can bypass this check.

use std::fmt;

/// Permitted operation codes and their names. None of them writes to the camera.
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
