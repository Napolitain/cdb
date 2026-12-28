//! Opening a camera over the network: trusting it once, and logging in.

use std::{
    io::{self, BufRead, IsTerminal, Write},
    path::Path,
};

use libcdb::{
    net::{
        Connection, Identity,
        known::{self, Known},
        ssh::{self, Login, SSH_PORT},
    },
    ptp::Result,
};

use super::{Command, failure};

/// Refuses what makes no sense, or is a risk, over the network.
pub(super) fn check(command: &Command) -> Result<()> {
    match command {
        Command::Devices => Err(failure(
            "`cdb devices` lists USB cameras; it cannot search the network yet",
        )),
        Command::Shoot(args) if args.only_computer => Err(failure(
            "over Wi-Fi photos are always saved on the cards too; leave out --only-computer",
        )),
        _ => Ok(()),
    }
}

/// Connects to the camera at `address`. The first time, the person compares its fingerprint.
pub(super) fn open(address: &str, home: &Path, input: &mut impl BufRead) -> Result<Connection> {
    // Questions go to stderr, so that the output of a command stays clean.
    let ask = &mut io::stderr();
    let place = (address, SSH_PORT);
    let known = known::load(home, address)?;
    let camera = match &known {
        Some(camera) => camera.clone(),
        None => trust(address, ssh::fingerprint(place)?, input, ask)?,
    };
    let login = Login {
        user: camera.user.clone(),
        password: password(&camera.user, input, ask)?,
    };
    // Shown by cameras that ask before they accept a computer.
    let identity = Identity {
        id: *b"cdb-remote-ptpip",
        name: "cdb".to_owned(),
    };
    let connection = ssh::connect(place, &camera.fingerprint, login, &identity)?;
    if known.is_none() {
        known::save(home, address, &camera)?;
    }
    Ok(connection)
}

/// Asks whether the fingerprint is the one that the camera shows, and for the user name.
fn trust(
    address: &str,
    fingerprint: String,
    input: &mut impl BufRead,
    ask: &mut impl Write,
) -> Result<Known> {
    writeln!(
        ask,
        "First connection to {address}. Its fingerprint is\n\n    {fingerprint}\n\n\
         Compare it with the one in the camera's menu, under Access Authen. Info."
    )?;
    write!(ask, "Are they the same? [y/N] ")?;
    if !matches!(line(input, ask)?.as_str(), "y" | "Y" | "yes") {
        return Err(failure("not connected, and no password was sent"));
    }
    write!(ask, "User name, from the same place: ")?;
    let user = line(input, ask)?;
    if user.is_empty() {
        return Err(failure("a user name is needed"));
    }
    Ok(Known { fingerprint, user })
}

/// Reads the password without showing it, or from a pipe.
fn password(user: &str, input: &mut impl BufRead, ask: &mut impl Write) -> Result<String> {
    let question = format!("Password of the camera for {user}: ");
    if io::stdin().is_terminal() {
        return Ok(rpassword::prompt_password(question)?);
    }
    write!(ask, "{question}")?;
    line(input, ask)
}

fn line(input: &mut impl BufRead, ask: &mut impl Write) -> Result<String> {
    ask.flush()?;
    let mut line = String::new();
    input.read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::{check, line, trust};
    use crate::cli::Cli;

    fn answer(text: &str) -> (String, Option<(String, String)>) {
        let mut asked = Vec::new();
        let known = trust(
            "192.168.1.5",
            "SHA256:abc".to_owned(),
            &mut text.as_bytes(),
            &mut asked,
        );
        let known = known.ok().map(|known| (known.fingerprint, known.user));
        (String::from_utf8_lossy(&asked).into_owned(), known)
    }

    #[test]
    fn a_camera_is_trusted_only_after_a_yes() {
        let (asked, known) = answer("y\nme\r\n");
        assert!(asked.contains("192.168.1.5") && asked.contains("SHA256:abc"));
        assert_eq!(known, Some(("SHA256:abc".to_owned(), "me".to_owned())));
        for no in ["", "\n", "n\nme\n", "y\n", "y\n\n"] {
            assert_eq!(answer(no).1, None, "{no:?}");
        }
    }

    #[test]
    fn spaces_in_a_password_are_kept() {
        let read = line(&mut &b" a b \r\nrest"[..], &mut Vec::new());
        assert_eq!(read.ok().as_deref(), Some(" a b "));
    }

    #[test]
    fn photos_only_on_the_computer_are_refused() {
        let allowed = |arguments: &[&str]| {
            let cli = Cli::parse_from([&["cdb", "--wifi", "192.168.1.5"], arguments].concat());
            check(&cli.command).is_ok()
        };
        assert!(allowed(&["get", "iso"]));
        assert!(allowed(&["shoot"]));
        assert!(!allowed(&["shoot", "--only-computer"]));
        assert!(!allowed(&["devices"]));
        assert!(Cli::try_parse_from(["cdb", "--wifi", "a", "--device", "b", "info"]).is_err());
    }
}
