//! The `cdb` executable. These tests never open a camera, even if one is connected.

use std::{io, process::Command};

#[test]
fn devices_prints_a_json_list() -> io::Result<()> {
    let output = Command::new(env!("CARGO_BIN_EXE_cdb"))
        .args(["devices", "--json"])
        .output()?;
    assert!(output.status.success());
    let list: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    assert!(list.is_array());
    Ok(())
}

#[test]
fn failure_is_reported_on_stderr() -> io::Result<()> {
    let output = Command::new(env!("CARGO_BIN_EXE_cdb"))
        .args(["info", "--device", "missing"])
        .output()?;
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no camera with ID missing"));
    Ok(())
}
