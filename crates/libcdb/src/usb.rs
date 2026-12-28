//! USB transport.

use std::{
    io::{self, Read, Write},
    time::Duration,
};

use nusb::{
    MaybeFuture,
    descriptors::TransferType,
    io::{EndpointRead, EndpointWrite},
    transfer::{Bulk, Direction, In, Out},
};

use crate::ptp::Wire;

// An Android app gets its cameras from the system instead.
#[cfg(not(target_os = "android"))]
mod list;
#[cfg(not(target_os = "android"))]
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "android"))]
pub use list::{Camera, Listing, cameras, without_ptp};

const STILL_IMAGE_CLASS: u8 = 6;
const TIMEOUT: Duration = Duration::from_secs(10);
const TRANSFER_SIZE: usize = 64 * 1024;

/// USB vendor ID of Sony, the only maker supported so far.
pub const SONY: u16 = 0x054C;

/// Opens the camera behind a USB device file that is already open, such as the one of
/// Android's `UsbDeviceConnection`. Java must not claim the interface itself.
///
/// # Errors
/// Fails if it is not a Sony camera in remote mode, or if the camera is gone or in use.
#[cfg(any(target_os = "android", target_os = "linux"))]
pub fn open_fd(file: std::os::fd::OwnedFd) -> io::Result<Connection> {
    let device = nusb::Device::from_fd(file)
        .wait()
        .map_err(io::Error::from)?;
    if device.device_descriptor().vendor_id() != SONY {
        return Err(io::Error::other("only Sony cameras are supported so far"));
    }
    let interface = device
        .active_configuration()
        .map_err(io::Error::other)?
        .interface_alt_settings()
        .find(|interface| interface.class() == STILL_IMAGE_CLASS)
        .ok_or_else(|| io::Error::other("the camera is not in remote mode"))?
        .interface_number();
    connect(&device, interface)
}

fn connect(device: &nusb::Device, number: u8) -> io::Result<Connection> {
    let interface = device
        .detach_and_claim_interface(number)
        .wait()
        .map_err(io::Error::from)?;
    let descriptor = interface
        .descriptor()
        .ok_or_else(|| io::Error::other("camera has no active PTP interface"))?;
    let address = |direction| {
        descriptor
            .endpoints()
            .find(|endpoint| {
                endpoint.transfer_type() == TransferType::Bulk && endpoint.direction() == direction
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

#[cfg(all(test, any(target_os = "android", target_os = "linux")))]
mod tests {
    use std::{fs::File, io};

    #[test]
    fn a_file_that_is_no_usb_device_is_refused() -> io::Result<()> {
        assert!(super::open_fd(File::open("/dev/null")?.into()).is_err());
        Ok(())
    }
}
