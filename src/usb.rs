//! USB transport.

use std::{
    io::{self, Read, Write},
    time::Duration,
};

use nusb::{
    DeviceInfo, MaybeFuture,
    descriptors::TransferType,
    io::{EndpointRead, EndpointWrite},
    transfer::{Bulk, Direction, In, Out},
};

use crate::ptp::Wire;

const STILL_IMAGE_CLASS: u8 = 6;
const TIMEOUT: Duration = Duration::from_secs(10);
const TRANSFER_SIZE: usize = 64 * 1024;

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
        let interface = device
            .detach_and_claim_interface(self.interface)
            .wait()
            .map_err(io::Error::from)?;
        let descriptor = interface
            .descriptor()
            .ok_or_else(|| io::Error::other("camera has no active PTP interface"))?;
        let address = |direction| {
            descriptor
                .endpoints()
                .find(|endpoint| {
                    endpoint.transfer_type() == TransferType::Bulk
                        && endpoint.direction() == direction
                })
                .map(|endpoint| endpoint.address())
                .ok_or_else(|| io::Error::other("camera lacks a bulk endpoint"))
        };
        let input = interface
            .endpoint::<Bulk, In>(address(Direction::In)?)
            .map_err(io::Error::from)?;
        let output = interface
            .endpoint::<Bulk, Out>(address(Direction::Out)?)
            .map_err(io::Error::from)?;
        Ok(Connection {
            input: input.reader(TRANSFER_SIZE).with_read_timeout(TIMEOUT),
            output: output.writer(TRANSFER_SIZE).with_write_timeout(TIMEOUT),
        })
    }
}

/// An open USB connection to a camera.
pub struct Connection {
    input: EndpointRead<Bulk>,
    output: EndpointWrite<Bulk>,
}

impl Wire for Connection {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.output.write_all(bytes)?;
        self.output.flush_end()
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        self.input.read_exact(buffer)
    }
}
