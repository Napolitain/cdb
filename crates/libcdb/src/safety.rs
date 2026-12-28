//! Allowlist deciding which PTP operations may ever reach a camera.
//!
//! Anything not listed here is refused, including operations whose effect is
//! unknown. Transports must accept only an [`Operation`], never a bare code, so
//! that no command (raw ones included) can bypass this check.
//!
//! Writing is separate: the only write operation is "set property", which is not
//! in the operation list and requires a [`WritableProperty`]. Pressing buttons
//! likewise requires a [`Button`].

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

/// A camera button that may be pressed. This enum is the whole list: no other control
/// can be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Shutter button, half pressed (Sony reference, page 653).
    HalfShutter,
    /// Shutter button, fully pressed (Sony reference, page 653).
    Shutter,
}

impl Button {
    /// Every allowed button.
    pub const ALL: [Self; 2] = [Self::HalfShutter, Self::Shutter];

    /// Returns the Sony control code.
    #[must_use]
    pub const fn code(self) -> u16 {
        match self {
            Self::HalfShutter => 0xD2C1,
            Self::Shutter => 0xD2C2,
        }
    }
}

/// Properties that may be written. Each is a documented camera setting: names and
/// meanings agree between libgphoto2 (`ptp.h`, `config.c`) and darkgrade
/// (`sony-property-definitions.ts`), or Sony's "Camera Control PTP 3 Reference" lists
/// them as Get/Set, with the page noted. Two of those are not marked for the ILCE-7RM5
/// there, but the camera itself reports them as settable.
///
/// Left out on purpose, although the camera reports them as settable: debug mode,
/// network and FTP, USB power, key lock, the overheating limit, date and time, file
/// numbering, and texts such as the copyright.
const WRITABLE: &[u16] = &[
    0x5005, // White balance
    0x5007, // Aperture
    0x500A, // Focus mode
    0x500B, // Metering mode
    0x500C, // Flash mode
    0x500E, // Exposure mode
    0x5010, // Exposure compensation
    0x5013, // Drive mode
    0xD027, // Proxy File Format (Movie) (p. 207)
    0xD046, // Monitor DISP (Screen Display) Mode (p. 224)
    0xD047, // Touch Operation (p. 224)
    0xD048, // Select Finder/Monitor (p. 225)
    0xD052, // S&Q Frame Rate (p. 231)
    0xD060, // Subject Recognition AF (p. 238)
    0xD061, // AF Transition Speed (p. 239)
    0xD062, // AF Subj Shift Sens (p. 240)
    0xD0D0, // S&Q Rec Frame Rate (p. 281)
    0xD0D1, // S&Q Record Setting (p. 283)
    0xD0D2, // Movie audio recording
    0xD0D5, // Time Code Format (p. 286)
    0xD0D6, // Time Code Run (p. 287)
    0xD0D7, // Time Code Make (p. 287)
    0xD0D8, // User Bit Time Rec (p. 288)
    0xD0D9, // SteadyShot (photo)
    0xD0DA, // SteadyShot (movie)
    0xD0DB, // Silent mode
    0xD0DC, // Silent Mode Aperture Drive in AF (p. 290)
    0xD0DD, // Silent Mode Shutter When Power OFF (p. 290)
    0xD0DE, // Silent Mode Auto Pixel Mapping (p. 291)
    0xD0DF, // Shutter type
    0xD0E0, // Picture Profile BlackLevel (p. 292)
    0xD0E1, // Picture Profile Gamma (p. 293)
    0xD0E2, // Picture Profile BlackGamma Range (p. 293)
    0xD0E3, // Picture Profile BlackGamma Level (p. 294)
    0xD0E4, // Picture Profile Knee Mode (p. 295)
    0xD0E5, // Picture Profile Knee AutoSet MaxPoint (p. 295)
    0xD0E6, // Picture Profile Knee AutoSet Sensitivity (p. 296)
    0xD0E7, // Picture Profile Knee ManualSet Point (p. 296)
    0xD0E8, // Picture Profile Knee ManualSet Slope (p. 297)
    0xD0E9, // Picture Profile Color Mode (p. 298)
    0xD0EA, // Picture Profile Saturation (p. 299)
    0xD0EB, // Picture Profile ColorPhase (p. 299)
    0xD0EC, // Picture Profile Color Depth Red (p. 300)
    0xD0ED, // Picture Profile Color Depth Green (p. 300)
    0xD0EE, // Picture Profile Color Depth Blue (p. 301)
    0xD0EF, // Picture Profile Color Depth Cyan (p. 301)
    0xD0F0, // Picture Profile Color Depth Magenta (p. 302)
    0xD0F1, // Picture Profile Color Depth Yellow (p. 303)
    0xD0F2, // Picture Profile Detail Level (p. 303)
    0xD0F3, // Picture Profile Detail Adjust Mode (p. 304)
    0xD0F4, // Picture Profile Detail Adjust V/H Balance (p. 304)
    0xD0F5, // Picture Profile Detail Adjust B/W Balance (p. 305)
    0xD0F6, // Picture Profile Detail Adjust Limit (p. 306)
    0xD0F7, // Picture Profile Detail Adjust Crispening (p. 306)
    0xD0F8, // Picture Profile Detail Adjust Highlight Detail (p. 307)
    0xD0FA, // Creative Look
    0xD0FB, // Creative Look Contrast (p. 309)
    0xD0FC, // Creative Look Highlights (p. 310)
    0xD0FD, // Creative Look Shadows (p. 311)
    0xD0FE, // Creative Look Fade (p. 311)
    0xD0FF, // Creative Look Saturation (p. 312)
    0xD100, // Creative Look Sharpness (p. 312)
    0xD101, // Creative Look Sharpness Range (p. 313)
    0xD102, // Creative Look Clarity (p. 314)
    0xD109, // Proxy Record Setting (p. 318)
    0xD133, // Flicker Less Shooting (p. 332, not listed for this model)
    0xD14D, // ISO Auto Min Shutter Speed Mode (p. 345, not listed for this model)
    0xD157, // Subject recognition
    0xD158, // Recognition target
    0xD159, // Right/left eye
    0xD15B, // Long exposure noise reduction (Sony reference, pages 95 and 354)
    0xD15C, // High ISO noise reduction (Sony reference, pages 95 and 355)
    0xD15D, // HLG Still Image (p. 355)
    0xD15E, // Color Space (Still Image) (p. 356)
    0xD15F, // Recording Media (Still Image) (p. 356)
    0xD160, // Recording Media (Movie) (p. 357)
    0xD161, // Auto Switch Media (p. 357)
    0xD166, // Bracket order (p. 360)
    0xD167, // Focus Bracket order (p. 360)
    0xD168, // Focus Bracket Exposure Lock 1st Img (p. 361)
    0xD169, // Focus Bracket Interval Until Next Shot (p. 361)
    0xD16A, // Interval REC (Still) Shooting Start Time (p. 362)
    0xD16B, // Interval REC (Still) Shooting Interval (p. 363)
    0xD16C, // Interval REC (Still) Number of Shots (p. 363)
    0xD16D, // Interval REC (Still) AE Tracking Sensitivity (p. 364)
    0xD16E, // Interval REC (Still) Shutter Type (p. 364)
    0xD16F, // Interval REC (Still) Shoot Interval Priority (p. 365)
    0xD170, // e-Front Curtain Shutter (p. 365)
    0xD171, // Wind Noise Reduct (p. 366)
    0xD173, // Auto Slow Shutter (p. 367)
    0xD177, // ISO Auto Min Shutter Speed Preset (p. 368)
    0xD178, // Soft Skin Effect (p. 369)
    0xD179, // Priority Set in AF-S (p. 369)
    0xD17A, // Priority Set in AF-C (p. 370)
    0xD17B, // Focus Magnification Time (p. 370)
    0xD17C, // Playback Volume Settings (p. 371)
    0xD17D, // Auto Review (p. 371)
    0xD17E, // Audio Signals (p. 372)
    0xD192, // Image Stabilization Steady Shot Adjust (p. 382)
    0xD193, // Image Stabilization Steady Shot Focal Length (p. 383)
    0xD1A2, // Lens Compensation Shading (p. 392)
    0xD1A3, // Lens Compensation Chromatic Aberration (p. 392)
    0xD1A4, // Lens Compensation Distortion (p. 393)
    0xD1A5, // Lens Compensation Breathing (p. 393)
    0xD1A6, // Focus Bracket Recording Folder (p. 394)
    0xD1A7, // Release without Lens (p. 394)
    0xD1A8, // Release without Card (p. 395)
    0xD1AA, // Priority Set in AWB (p. 396)
    0xD1AB, // AF Illuminator (p. 396)
    0xD1AC, // Aperture Drive in AF (p. 397)
    0xD1AD, // AF with Shutter (p. 397)
    0xD1AE, // Full Time DMF (p. 398)
    0xD1AF, // Pre-AF
    0xD1B0, // Display Quality (Finder/Monitor) (p. 399)
    0xD1B3, // Anti-dust Shutter When Power Off (p. 400)
    0xD1B6, // ISO Auto Range Limit (min) (p. 402)
    0xD1B7, // ISO Auto Range Limit (max) (p. 402)
    0xD1B8, // Face/eye frame display
    0xD1BA, // AF in Focus Magnifier (p. 403)
    0xD1BD, // Initial Focus Magnifier (Still) (p. 405)
    0xD1C7, // APS-C/Super 35mm Shooting (p. 407)
    0xD1DE, // Grid Line Display (p. 419)
    0xD1E5, // Face Priority in Multi Metering (p. 423)
    0xD1E6, // Subject Recognition Person Tracking Subject Shift Range (p. 423)
    0xD1E7, // Subject Recognition Animal+Bird Priority (p. 424)
    0xD1E8, // Subject Recognition Animal+Bird Detection Parts (p. 425)
    0xD1E9, // Subject Recognition Animal (Still) Tracking Subject Shift Range (p. 425)
    0xD1EA, // Subject Recognition Animal (Still) Tracking Sensitivity (p. 426)
    0xD1EB, // Subject Recognition Animal (Still) Detection Sensitivity (p. 426)
    0xD1EC, // Subject Recognition Animal (Still) Detection Parts (p. 427)
    0xD1ED, // Subject Recognition Bird Tracking Subject Shift Range (p. 427)
    0xD1EE, // Subject Recognition Bird Tracking Sensitivity (p. 428)
    0xD1EF, // Subject Recognition Bird Detection Sensitivity (p. 428)
    0xD1F0, // Subject Recognition Bird Detection Parts (p. 429)
    0xD1F1, // Subject Recognition Insect Tracking Subject Shift Range (p. 429)
    0xD1F2, // Subject Recognition Insect Tracking Sensitivity (p. 430)
    0xD1F3, // Subject Recognition Insect Detection Sensitivity (p. 431)
    0xD1F4, // Subject Recognition Car/Train Tracking Subject Shift Range (p. 431)
    0xD1F5, // Subject Recognition Car/Train Tracking Sensitivity (p. 432)
    0xD1F6, // Subject Recognition Car/Train Detection Sensitivity (p. 432)
    0xD1F7, // Subject Recognition Plane Tracking Subject Shift Range (p. 433)
    0xD1F8, // Subject Recognition Plane Tracking Sensitivity (p. 433)
    0xD1F9, // Subject Recognition Plane Detection Sensitivity (p. 434)
    0xD1FA, // Subject Recognition Priority on registered face (p. 434)
    0xD1FB, // Monitor Brightness Type (p. 435)
    0xD1FC, // Monitor Brightness Manual (p. 435)
    0xD1FD, // TC/UB Display Setting (p. 436)
    0xD1FE, // Gamma Display Assist (p. 436)
    0xD1FF, // Gamma Display Assist Type (p. 437)
    0xD200, // Flash Compensation (p. 438)
    0xD201, // Dynamic Range Optimizer (p. 438)
    0xD203, // Image size
    0xD20D, // Shutter speed
    0xD20F, // Color temperature
    0xD210, // Biaxial Fine-Tuning G-M Direction (p. 448)
    0xD211, // Aspect ratio
    0xD21C, // Biaxial Fine-Tuning A-B Direction (p. 454)
    0xD21E, // ISO
    0xD222, // Where photos are saved over USB (also written by libgphoto2)
    0xD22C, // Focus area
    0xD231, // Live View Display Effect (p. 465)
    0xD23A, // Pixel Shift Shooting Number (p. 468)
    0xD23B, // Pixel Shift Shooting Interval (p. 468)
    0xD23F, // Picture profile
    0xD241, // Movie file format
    0xD242, // Movie recording setting
    0xD24F, // Interval REC (Still) Mode (p. 479)
    0xD252, // JPEG quality
    0xD253, // Still file format
    0xD255, // AF Tracking Sensitivity (Still) (p. 483)
    0xD25A, // Priority: whether the computer may change settings
    0xD25F, // Zoom range
    0xD262, // Wireless Flash Setting (p. 491)
    0xD263, // Red Eye Reduction (p. 491)
    0xD26A, // Live view quality
    0xD283, // Function of Touch Operation (p. 507)
    0xD286, // Movie frame rate
    0xD287, // Compression File Format (Still) (p. 511)
    0xD288, // RAW compression
    0xD289, // Media Slot1 RAW File Type (p. 512)
    0xD28A, // Media Slot2 RAW File Type (p. 512)
    0xD28B, // Media Slot1 File Format (Still) (p. 513)
    0xD28C, // Media Slot2 File Format (Still) (p. 514)
    0xD28D, // Media SLOT1 Image Quality (p. 514)
    0xD28E, // Media SLOT2 Image Quality (p. 515)
    0xD28F, // Media SLOT1 Image Size (p. 515)
    0xD290, // Media SLOT2 Image Size (p. 517)
    0xD29C, // Movie Rec Self timer (p. 522)
    0xD29D, // Movie Rec Self timer Count time (p. 523)
    0xD29F, // Movie Rec Self timer Continuous (p. 524)
    0xD2A1, // Focus Bracket Shot Num (p. 525)
    0xD2A2, // Focus Bracket Focus Range (p. 526)
    0xD2A4, // Bulb Timer Setting (p. 526)
    0xD2A5, // Bulb Exposure Time Setting (p. 527)
    0xD2B2, // Play Set of Multi. Media (p. 535)
    0xE00D, // Recorder Control Proxy Setting (p. 547)
    0xE0CD, // Enlarge Screen Setting (p. 618)
    0xE10F, // Grid Line Type (p. 642)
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

    /// Whether Sony allows writing this encoded value, even if the camera lists it.
    ///
    /// Camera Control PTP 3 Reference, Pixel Shift Shooting Number: "When setting this device
    /// property, do not use other than 1 Sheet (0x0001) and 4 Sheets (0x0004)."
    #[must_use]
    pub const fn allows(self, value: &[u8]) -> bool {
        self.0 != 0xD23A || matches!(value, [1 | 4, 0])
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
