//! Lets the Android app use `libcdb`. It only converts types: what is allowed, and how the
//! camera is used, is decided in `libcdb`.

use std::{
    fmt,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

mod remote;
#[cfg(any(test, feature = "fake"))]
mod simulated;

use remote::Remote;

uniffi::setup_scaffolding!();

#[cfg(not(feature = "fake"))]
type Link = libcdb::usb::Connection;
#[cfg(feature = "fake")]
type Link = simulated::Simulated;

/// Why something failed, for display.
#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CameraError {
    /// The camera, the connection or a file.
    Failed(String),
}

impl fmt::Display for CameraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Failed(message) = self;
        f.write_str(message)
    }
}

impl std::error::Error for CameraError {}

impl From<libcdb::ptp::Error> for CameraError {
    fn from(error: libcdb::ptp::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

impl From<std::io::Error> for CameraError {
    fn from(error: std::io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

impl From<uniffi::UnexpectedUniFFICallbackError> for CameraError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Failed(error.reason)
    }
}

/// Result of a call from the app.
pub type Result<T> = std::result::Result<T, CameraError>;

/// A setting of the camera.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Setting {
    /// Name, as on the command line.
    pub name: String,
    /// Current value.
    pub value: String,
    /// Whether it can be changed now.
    pub writable: bool,
    /// Values the camera accepts now. Empty if it accepts a range.
    pub choices: Vec<String>,
    /// Describes the range, if it accepts one.
    pub range: Option<String>,
}

/// A setting that changed, or that could not be changed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Change {
    /// Name of the setting.
    pub name: String,
    /// Value before.
    pub from: String,
    /// Value after, or the wanted value.
    pub to: String,
    /// Why it was not changed, if it was not.
    pub problem: Option<String>,
}

/// What a request to change settings did.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Report {
    /// Every setting it was about. Empty if there was nothing to change.
    pub changes: Vec<Change>,
    /// The error that ended the work early, such as a lost connection.
    pub stopped: Option<String>,
}

/// Told what happens while photos are taken.
#[uniffi::export(with_foreign)]
pub trait Observer: Send + Sync {
    /// Settings were changed so that no photo is lost.
    ///
    /// # Errors
    /// An error stops the work before any photo is taken.
    fn changed(&self, report: Report) -> Result<()>;

    /// Photos taken on the camera are copied from now on.
    ///
    /// # Errors
    /// An error stops the work.
    fn ready(&self) -> Result<()>;

    /// A photo was written to `path`, which now belongs to the app.
    ///
    /// # Errors
    /// An error stops the work.
    fn saved(&self, path: String, bytes: u64) -> Result<()>;

    /// Whether to stop. Asked often.
    fn stopped(&self) -> bool;
}

/// A connected camera. Calls wait for each other, so none belongs on the UI thread.
#[derive(uniffi::Object)]
pub struct Camera {
    model: String,
    remote: Mutex<Option<Remote<Link>>>,
}

#[uniffi::export]
impl Camera {
    /// Connects to the camera behind the file descriptor of a `UsbDeviceConnection`, on which
    /// `claimInterface` was not called. The app closes that after [`Camera::disconnect`].
    /// History for undo is kept in `home`.
    ///
    /// # Errors
    /// Fails if it is no Sony camera in remote mode, or if another app uses it.
    #[uniffi::constructor]
    pub fn connect(descriptor: i32, home: &str) -> Result<Arc<Self>> {
        let remote = Remote::connect(open(descriptor)?, Path::new(home))?;
        Ok(Arc::new(Self {
            model: remote.model().to_owned(),
            remote: Mutex::new(Some(remote)),
        }))
    }

    /// Model name, such as ILCE-7RM5.
    #[must_use]
    pub fn model(&self) -> String {
        self.model.clone()
    }

    /// Reads the settings this camera has.
    ///
    /// # Errors
    /// Fails if the connection does.
    pub fn settings(&self) -> Result<Vec<Setting>> {
        self.with(Remote::settings)
    }

    /// Changes a setting and records it for undo.
    ///
    /// # Errors
    /// Fails if the setting is unknown. What the camera refused is in the report.
    pub fn change(&self, name: &str, value: &str) -> Result<Report> {
        self.with(|remote| remote.change(name, value))
    }

    /// Takes back the last recorded change.
    ///
    /// # Errors
    /// Fails if there is nothing to undo.
    pub fn undo(&self) -> Result<Report> {
        self.with(Remote::undo)
    }

    /// Takes one photo, or one whole burst if Pixel Shift is on, and copies it.
    ///
    /// # Errors
    /// Fails if the camera takes no photo, or one cannot be copied.
    pub fn shoot(&self, directory: &str, observer: &dyn Observer) -> Result<()> {
        self.with(|remote| remote.shoot(Path::new(directory), observer))
    }

    /// Copies photos taken on the camera until the observer says stop.
    ///
    /// # Errors
    /// Fails if the connection does, or if a photo cannot be copied.
    pub fn tether(&self, directory: &str, observer: &dyn Observer) -> Result<()> {
        self.with(|remote| remote.tether(Path::new(directory), observer))
    }

    /// Ends the session, so that others can use the camera. Later calls fail.
    ///
    /// # Errors
    /// Fails if the camera is already gone.
    pub fn disconnect(&self) -> Result<()> {
        let remote = self.lock().take();
        remote.map_or(Ok(()), Remote::disconnect)
    }
}

impl Camera {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Remote<Link>>> {
        self.remote.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<T>(&self, work: impl FnOnce(&mut Remote<Link>) -> Result<T>) -> Result<T> {
        let mut remote = self.lock();
        let result = remote.as_mut().map_or_else(
            || {
                Err(CameraError::Failed(
                    "the camera is not connected".to_owned(),
                ))
            },
            work,
        );
        drop(remote);
        result
    }
}

#[cfg(all(not(feature = "fake"), any(target_os = "android", target_os = "linux")))]
#[allow(unsafe_code)]
fn open(descriptor: i32) -> Result<Link> {
    if descriptor < 0 {
        return Err(CameraError::Failed("invalid USB connection".to_owned()));
    }
    // SAFETY: the app keeps its `UsbDeviceConnection` open during this call, and the
    // descriptor is duplicated here instead of taken over.
    let borrowed = unsafe { std::os::fd::BorrowedFd::borrow_raw(descriptor) };
    Ok(libcdb::usb::open_fd(borrowed.try_clone_to_owned()?)?)
}

/// So that the rest can be built and tested on any computer.
#[cfg(all(
    not(feature = "fake"),
    not(any(target_os = "android", target_os = "linux"))
))]
fn open(_: i32) -> Result<Link> {
    Err(CameraError::Failed("only for Android".to_owned()))
}

#[cfg(feature = "fake")]
#[allow(clippy::unnecessary_wraps)] // Opening USB can fail.
fn open(_: i32) -> Result<Link> {
    Ok(simulated::Simulated::default())
}
