//! The simulated camera at the pace of a real one, to try the app without a camera.

use std::io;

use libcdb::{fake::FakeCamera, ptp::Wire};

const PICTURE: &[u8] = include_bytes!("../../app/src/test/sample.jpg");
const LIST_PROPERTIES: u16 = 0x9209;
/// Property listings in a row, about three seconds of tethering, after which somebody presses
/// the shutter button on the camera.
const PATIENCE: usize = 30;

/// A camera that never runs out of photos.
pub struct Simulated {
    camera: FakeCamera,
    taken: usize,
    listings: usize,
}

impl Default for Simulated {
    fn default() -> Self {
        Self {
            camera: FakeCamera::a7r5(),
            taken: 0,
            listings: 0,
        }
    }
}

impl Simulated {
    fn photo(&mut self) -> (String, Vec<u8>) {
        self.taken += 1;
        (format!("SIM{:05}.JPG", self.taken), PICTURE.to_vec())
    }
}

impl Wire for Simulated {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.camera.exposures.is_empty() {
            let photo = self.photo();
            self.camera.exposures.push_back(vec![photo]);
        }
        let lists = bytes.get(6..8) == Some(&LIST_PROPERTIES.to_le_bytes());
        self.listings = if lists { self.listings + 1 } else { 0 };
        if self.listings == PATIENCE {
            self.listings = 0;
            let photo = self.photo();
            self.camera.photos.push_back(photo);
        }
        (&mut self.camera).send(bytes)
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        (&mut self.camera).receive(buffer)
    }
}
