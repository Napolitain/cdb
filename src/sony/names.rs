//! Names of known properties.
//!
//! Sony codes and names come from darkgrade's `sony-property-definitions.ts`
//! (<https://github.com/darkgrade/darkgrade>, Apache-2.0). Codes from 0x5000 to
//! 0x5FFF are standard PTP properties.

/// Known properties, ordered by code.
const PROPERTIES: &[(u16, &str)] = &[
    (0x5004, "CompressionSetting"),
    (0x5005, "WhiteBalance"),
    (0x5007, "Aperture"),
    (0x500A, "FocusMode"),
    (0x500B, "ExposureMeteringMode"),
    (0x500C, "FlashMode"),
    (0x500E, "ExposureProgramMode"),
    (0x5010, "ExposureCompensation"),
    (0x5013, "StillCaptureMode"),
    (0xD00E, "ShutterAngle"),
    (0xD01C, "GainControlSetting"),
    (0xD0BC, "CameraOperatingMode"),
    (0xD0D2, "AudioRecording"),
    (0xD0D9, "ImageStabilizationSteadyShot"),
    (0xD0DA, "MovieImageStabilizationSteadyShot"),
    (0xD0DB, "SilentMode"),
    (0xD0DF, "ShutterType"),
    (0xD0FA, "CreativeLook"),
    (0xD150, "UsbPowerSupply"),
    (0xD157, "SubjectRecognitionInAF"),
    (0xD158, "RecognitionTarget"),
    (0xD159, "RightLeftEyeSelect"),
    (0xD1AF, "PreAF"),
    (0xD1B5, "MeteredExposure"),
    (0xD1B8, "FaceEyeFrameDisplay"),
    (0xD203, "SonyImageSize"),
    (0xD207, "OsdImageMode"),
    (0xD20D, "ShutterSpeed"),
    (0xD20F, "ColorTemperature"),
    (0xD211, "AspectRatio"),
    (0xD213, "FocusIndication"),
    (0xD214, "ZoomPosition"),
    (0xD215, "ShootingFileInfo"),
    (0xD21D, "MovieRecordingState"),
    (0xD21E, "Iso"),
    (0xD221, "LiveViewStatus"),
    (0xD222, "StillImageSaveDestination"),
    (0xD223, "DateTimeSetting"),
    (0xD22C, "FocusArea"),
    (0xD23F, "PictureProfile"),
    (0xD240, "CreativeStyle"),
    (0xD241, "MovieFileFormat"),
    (0xD242, "MovieRecordingSetting"),
    (0xD251, "DeviceOverheatingState"),
    (0xD252, "JpegQuality"),
    (0xD253, "StillFileFormat"),
    (0xD25A, "PositionKeySetting"),
    (0xD25B, "ZoomEnableStatus"),
    (0xD25C, "ZoomScale"),
    (0xD25D, "ZoomBarInfo"),
    (0xD25E, "ZoomSpeed"),
    (0xD25F, "ZoomSetting"),
    (0xD260, "ZoomTypeStatus"),
    (0xD268, "PcSaveImageSize"),
    (0xD26A, "LiveViewImageQuality"),
    (0xD286, "MovieRecordingFrameRate"),
    (0xD288, "RawFileCompressionType"),
    (0xD295, "ContentTransferEnable"),
    (0xD2C1, "ShutterHalfReleaseButton"),
    (0xD2C2, "ShutterReleaseButton"),
    (0xD2C8, "MovieRecButton"),
    (0xD2E6, "S1S2Button"),
    (0xD312, "SetPostViewEnable"),
    (0xD313, "SetLiveViewEnable"),
    (0xE043, "FocusPositionCurrentValue"),
    (0xE050, "AudioInputMasterLevel"),
];

/// Returns the name of property `code`, if known.
pub fn property(code: u16) -> Option<&'static str> {
    PROPERTIES
        .binary_search_by_key(&code, |&(known, _)| known)
        .ok()
        .map(|index| PROPERTIES[index].1)
}

#[cfg(test)]
mod tests {
    use super::{PROPERTIES, property};

    #[test]
    fn every_listed_property_can_be_found() {
        for &(code, name) in PROPERTIES {
            assert_eq!(property(code), Some(name));
        }
        assert_eq!(property(0xFFFF), None);
    }
}
