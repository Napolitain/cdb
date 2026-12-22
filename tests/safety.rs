//! The safety allowlist seen from outside the crate.

use cdb::safety::{Forbidden, ForbiddenProperty, Operation, WritableProperty};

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
const REVIEWED_WRITES: [u16; 37] = [
    0x5005, 0x5007, 0x500A, 0x500B, 0x500C, 0x500E, 0x5010, 0x5013, 0xD0D2, 0xD0D9, 0xD0DA, 0xD0DB,
    0xD0DF, 0xD0FA, 0xD157, 0xD158, 0xD159, 0xD15B, 0xD15C, 0xD1AF, 0xD1B8, 0xD203, 0xD20D, 0xD20F,
    0xD211, 0xD21E, 0xD22C, 0xD23F, 0xD241, 0xD242, 0xD252, 0xD253, 0xD25A, 0xD25F, 0xD26A, 0xD286,
    0xD288,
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
