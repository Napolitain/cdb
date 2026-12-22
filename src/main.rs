//! `cdb` command-line entry point.

use std::process::ExitCode;

fn main() -> ExitCode {
    cdb::cli::main()
}
