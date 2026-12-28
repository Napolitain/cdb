//! `cdb` command-line entry point.

use std::process::ExitCode;

mod cli;

fn main() -> ExitCode {
    cli::main()
}
