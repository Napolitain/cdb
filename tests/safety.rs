//! The safety allowlist seen from outside the crate.

use cdb::safety::{Forbidden, Operation};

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
