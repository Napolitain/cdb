//! Finding cameras among the USB devices of a computer.

use std::io;

use nusb::{DeviceInfo, MaybeFuture};

#[cfg(target_os = "macos")]
use super::macos;
use super::{Connection, STILL_IMAGE_CLASS};

/// How a connected camera is presented to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// Identifier for selecting the camera while it stays connected.
    pub id: String,
    /// USB vendor ID.
    pub vendor: u16,
    /// USB product ID.
    pub product: u16,
    /// Product name from the USB descriptor.
    pub name: String,
}

/// A camera found on USB.
#[derive(Debug)]
pub struct Camera {
    info: DeviceInfo,
    interface: u8,
}

/// Lists the connected cameras that offer a PTP interface.
///
/// # Errors
/// Fails if the system's USB devices cannot be listed.
pub fn cameras() -> io::Result<Vec<Camera>> {
    let devices = nusb::list_devices().wait().map_err(io::Error::from)?;
    Ok(devices
        .filter_map(|info| {
            let interface = info
                .interfaces()
                .find(|interface| interface.class() == STILL_IMAGE_CLASS)?
                .interface_number();
            Some(Camera { info, interface })
        })
        .collect())
}

/// USB IDs of connected `vendor` devices that offer no PTP interface, such as a
/// camera that is only charging or is in another USB mode.
///
/// # Errors
/// Fails if the system's USB devices cannot be listed.
pub fn without_ptp(vendor: u16) -> io::Result<Vec<(u16, u16)>> {
    let devices = nusb::list_devices().wait().map_err(io::Error::from)?;
    Ok(devices
        .filter(|info| info.vendor_id() == vendor)
        .filter(|info| {
            info.interfaces()
                .all(|interface| interface.class() != STILL_IMAGE_CLASS)
        })
        .map(|info| (info.vendor_id(), info.product_id()))
        .collect())
}

impl Camera {
    /// Describes the camera without opening it.
    #[must_use]
    pub fn listing(&self) -> Listing {
        Listing {
            id: format!("{}:{}", self.info.bus_id(), self.info.device_address()),
            vendor: self.info.vendor_id(),
            product: self.info.product_id(),
            name: self
                .info
                .product_string()
                .unwrap_or("unknown camera")
                .to_owned(),
        }
    }

    /// Opens the camera's PTP interface.
    ///
    /// # Errors
    /// Fails if the camera is gone, in use, or lacks the expected endpoints.
    pub fn open(&self) -> io::Result<Connection> {
        let device = self.info.open().wait().map_err(io::Error::from)?;
        super::connect(&device, self.interface)
    }

    /// Opens the camera's PTP interface like [`Camera::open`]. If the service of macOS for
    /// importing photos holds the camera, that is stopped first, unless Photos or Image Capture
    /// is running. macOS starts it again when it is needed.
    ///
    /// # Errors
    /// Fails if the camera is gone, in use by another program, or lacks the expected endpoints.
    pub fn take(&self) -> io::Result<Connection> {
        #[cfg(target_os = "macos")]
        return macos::take(self.info.location_id(), self.interface, || self.open());
        #[cfg(not(target_os = "macos"))]
        self.open()
    }
}
