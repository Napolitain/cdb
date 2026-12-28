//! The safety allowlist seen from outside the crate.

use libcdb::safety::{Button, Forbidden, ForbiddenProperty, Operation, WritableProperty};

/// Reviewed separately from the implementation: extending the allowlist must
/// also be a deliberate change here.
const REVIEWED: [u16; 16] = [
    0x1001, 0x1002, 0x1003, 0x1004, 0x1005, 0x1006, 0x1007, 0x1008, 0x1009, 0x100A, 0x1014, 0x1015,
    0x101B, 0x9201, 0x9202, 0x9209,
];

#[test]
fn only_reviewed_operations_are_allowed() {
    let allowed: Vec<u16> = (0..=u16::MAX)
        .filter(|&code| Operation::try_from(code).is_ok())
        .collect();
    assert_eq!(allowed, REVIEWED);
}

/// Documented settings only, reviewed separately like [`REVIEWED`].
const REVIEWED_WRITES: [u16; 198] = [
    0x5005, 0x5007, 0x500A, 0x500B, 0x500C, 0x500E, 0x5010, 0x5013, 0xD027, 0xD046, 0xD047, 0xD048,
    0xD052, 0xD060, 0xD061, 0xD062, 0xD0D0, 0xD0D1, 0xD0D2, 0xD0D5, 0xD0D6, 0xD0D7, 0xD0D8, 0xD0D9,
    0xD0DA, 0xD0DB, 0xD0DC, 0xD0DD, 0xD0DE, 0xD0DF, 0xD0E0, 0xD0E1, 0xD0E2, 0xD0E3, 0xD0E4, 0xD0E5,
    0xD0E6, 0xD0E7, 0xD0E8, 0xD0E9, 0xD0EA, 0xD0EB, 0xD0EC, 0xD0ED, 0xD0EE, 0xD0EF, 0xD0F0, 0xD0F1,
    0xD0F2, 0xD0F3, 0xD0F4, 0xD0F5, 0xD0F6, 0xD0F7, 0xD0F8, 0xD0FA, 0xD0FB, 0xD0FC, 0xD0FD, 0xD0FE,
    0xD0FF, 0xD100, 0xD101, 0xD102, 0xD109, 0xD133, 0xD14D, 0xD157, 0xD158, 0xD159, 0xD15B, 0xD15C,
    0xD15D, 0xD15E, 0xD15F, 0xD160, 0xD161, 0xD166, 0xD167, 0xD168, 0xD169, 0xD16A, 0xD16B, 0xD16C,
    0xD16D, 0xD16E, 0xD16F, 0xD170, 0xD171, 0xD173, 0xD177, 0xD178, 0xD179, 0xD17A, 0xD17B, 0xD17C,
    0xD17D, 0xD17E, 0xD192, 0xD193, 0xD1A2, 0xD1A3, 0xD1A4, 0xD1A5, 0xD1A6, 0xD1A7, 0xD1A8, 0xD1AA,
    0xD1AB, 0xD1AC, 0xD1AD, 0xD1AE, 0xD1AF, 0xD1B0, 0xD1B3, 0xD1B6, 0xD1B7, 0xD1B8, 0xD1BA, 0xD1BD,
    0xD1C7, 0xD1DE, 0xD1E5, 0xD1E6, 0xD1E7, 0xD1E8, 0xD1E9, 0xD1EA, 0xD1EB, 0xD1EC, 0xD1ED, 0xD1EE,
    0xD1EF, 0xD1F0, 0xD1F1, 0xD1F2, 0xD1F3, 0xD1F4, 0xD1F5, 0xD1F6, 0xD1F7, 0xD1F8, 0xD1F9, 0xD1FA,
    0xD1FB, 0xD1FC, 0xD1FD, 0xD1FE, 0xD1FF, 0xD200, 0xD201, 0xD203, 0xD20D, 0xD20F, 0xD210, 0xD211,
    0xD21C, 0xD21E, 0xD222, 0xD22C, 0xD231, 0xD23A, 0xD23B, 0xD23F, 0xD241, 0xD242, 0xD24F, 0xD252,
    0xD253, 0xD255, 0xD25A, 0xD25F, 0xD262, 0xD263, 0xD26A, 0xD283, 0xD286, 0xD287, 0xD288, 0xD289,
    0xD28A, 0xD28B, 0xD28C, 0xD28D, 0xD28E, 0xD28F, 0xD290, 0xD29C, 0xD29D, 0xD29F, 0xD2A1, 0xD2A2,
    0xD2A4, 0xD2A5, 0xD2B2, 0xE00D, 0xE0CD, 0xE10F,
];

#[test]
fn only_reviewed_properties_can_be_written() {
    let allowed: Vec<u16> = (0..=u16::MAX)
        .filter(|&code| WritableProperty::try_from(code).is_ok())
        .collect();
    assert_eq!(allowed, REVIEWED_WRITES);
    assert_eq!(
        WritableProperty::try_from(0xD150),
        Err(ForbiddenProperty(0xD150))
    );
    assert!(ForbiddenProperty(0xD150).to_string().contains("0xd150"));
}

#[test]
fn risky_properties_stay_forbidden_even_if_the_camera_offers_them() {
    let risky = [
        0xE0D5, // Debug mode
        0xD049, // Overheating limit
        0xD04A, // Body key lock
        0xD041, // FTP function
        0xD04E, // Automatic FTP transfer
        0xD27C, // FTP server
        0xD150, // USB power supply
        0xD223, // Date and time
        0xD1C8, // File numbering, which can be reset
        0xD2B5, // Movie file numbering
        0xD0F9, // Overwrites a picture profile
        0xE042, // Moves the focus motor
    ];
    for code in risky {
        assert!(WritableProperty::try_from(code).is_err(), "{code:#06x}");
    }
}

#[test]
fn allowed_operation_keeps_its_identity() {
    let operation = Operation::try_from(0x1001);
    assert_eq!(operation.map(Operation::code), Ok(0x1001));
    assert_eq!(operation.map(Operation::name), Ok("GetDeviceInfo"));
}

#[test]
fn refusal_names_the_operation() {
    // 0x96F5 is Sony's QX "SendUpdateFile".
    assert_eq!(Operation::try_from(0x96F5), Err(Forbidden(0x96F5)));
    assert_eq!(
        Forbidden(0x96F5).to_string(),
        "PTP operation 0x96f5 is not on the safety allowlist"
    );
}

#[test]
fn only_the_shutter_can_be_pressed() {
    assert_eq!(Button::ALL.map(Button::code), [0xD2C1, 0xD2C2]);
}

#[test]
fn only_one_or_four_pixel_shift_shots_are_written() -> Result<(), ForbiddenProperty> {
    let shots = WritableProperty::try_from(0xD23A)?;
    for value in 0..=u16::MAX {
        assert_eq!(shots.allows(&value.to_le_bytes()), [1, 4].contains(&value));
    }
    assert!(!shots.allows(&[4]));
    assert!(WritableProperty::try_from(0xD21E)?.allows(&[16, 0, 0, 0]));
    Ok(())
}

#[test]
fn pixel_shift_is_never_switched_or_cancelled() {
    // Sony's PTP 2 reference (page 27) does not list these controls for the ILCE-7RM5.
    let undocumented = [0xD2D3, 0xD2D4];
    assert!(!Button::ALL.iter().any(|b| undocumented.contains(&b.code())));
    // As properties they are no way around it. The mode, status and progress are read-only.
    for code in undocumented.into_iter().chain([0xD239, 0xD23C, 0xD23D]) {
        assert!(WritableProperty::try_from(code).is_err(), "{code:#06x}");
    }
}
