//! Command-line interface.

use std::{
    io::{self, Write},
    process::ExitCode,
};

use clap::{Args, Parser, Subcommand};
use serde_json::{Value as Json, json};

use crate::{
    ptp::{DeviceInfo, Error, Result, Session, Value, Wire},
    sony::{self, Capabilities, Choices, Properties, Property},
    usb::{self, Listing},
};

const SONY_VENDOR: u16 = 0x054C;

/// Camera bridge. Never modifies firmware.
#[derive(Debug, Parser)]
#[command(version)]
struct Cli {
    /// Camera to use, as shown by `cdb devices`
    #[arg(short, long, global = true, value_name = "ID")]
    device: Option<String>,
    /// Print JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List connected cameras
    Devices,
    /// Show the camera's model, firmware and capabilities
    Info,
    /// Show every property the camera reports
    Props(PropsArgs),
}

#[derive(Debug, Args)]
struct PropsArgs {
    /// Only properties whose name or code contains this text
    filter: Option<String>,
    /// Only properties cdb has no name for
    #[arg(long)]
    unknown: bool,
}

/// Runs the command line and reports failures on stderr.
#[must_use]
pub fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cdb: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli, out: &mut impl Write) -> Result<()> {
    let cameras = usb::cameras()?;
    let listings: Vec<Listing> = cameras.iter().map(usb::Camera::listing).collect();
    if matches!(cli.command, Command::Devices) {
        return devices(&listings, cli.json, out);
    }
    let idle = usb::without_ptp(SONY_VENDOR)?;
    let index = select(&listings, cli.device.as_deref(), &idle)?;
    let connection = cameras[index].open().map_err(|error| {
        failure(&format!(
            "cannot open the camera: {error}\n\
             Another program may be using it: quit Photos, Image Capture and Sony apps.\n\
             On macOS, run `killall -9 ptpcamerad`, then retry.\n\
             On Linux, check your udev permissions."
        ))
    })?;
    query(connection, cli, out)
}

fn failure(message: &str) -> Error {
    Error::Io(io::Error::other(message.to_owned()))
}

/// Picks the camera to use. `idle` holds Sony devices that offer no control
/// interface, to explain why no camera was found.
fn select(cameras: &[Listing], id: Option<&str>, idle: &[(u16, u16)]) -> Result<usize> {
    let index = match (id, cameras, idle) {
        (Some(id), _, _) => cameras
            .iter()
            .position(|camera| camera.id == id)
            .ok_or_else(|| failure(&format!("no camera with ID {id}; see `cdb devices`")))?,
        (None, [_], _) => 0,
        (None, [], [(vendor, product), ..]) => {
            return Err(failure(&format!(
                "a Sony device ({vendor:04x}:{product:04x}) is connected, but not in remote mode\n\
                 If it is the camera, set USB Connection Mode to Remote Shooting and reconnect it."
            )));
        }
        (None, [], []) => {
            return Err(failure(
                "no camera found\n\
                 Turn it on, use a USB data cable, and set USB Connection Mode to Remote Shooting.",
            ));
        }
        (None, _, _) => {
            return Err(failure(
                "several cameras found; choose one with --device (see `cdb devices`)",
            ));
        }
    };
    if cameras[index].vendor == SONY_VENDOR {
        Ok(index)
    } else {
        Err(failure("only Sony cameras are supported so far"))
    }
}

fn devices(cameras: &[Listing], as_json: bool, out: &mut impl Write) -> Result<()> {
    if as_json {
        let list = cameras.iter().map(|camera| {
            json!({
                "id": camera.id,
                "usb": format!("{:04x}:{:04x}", camera.vendor, camera.product),
                "name": camera.name,
            })
        });
        return print_json(&list.collect(), out);
    }
    for camera in cameras {
        writeln!(
            out,
            "{}\t{:04x}:{:04x}\t{}",
            camera.id, camera.vendor, camera.product, camera.name
        )?;
    }
    Ok(())
}

fn query<W: Wire>(wire: W, cli: &Cli, out: &mut impl Write) -> Result<()> {
    let mut session = Session::open(wire)?;
    let result = answer(&mut session, cli, out);
    // Close even after a failure, but report the first error.
    let closed = session.close();
    result.and(closed)
}

fn answer<W: Wire>(session: &mut Session<W>, cli: &Cli, out: &mut impl Write) -> Result<()> {
    let info = session.device_info()?;
    let capabilities = sony::connect(session)?;
    match &cli.command {
        Command::Props(args) => props(&sony::properties(session)?, args, cli.json, out),
        Command::Info | Command::Devices => show_info(&info, &capabilities, cli.json, out),
    }
}

fn show_info(
    info: &DeviceInfo,
    capabilities: &Capabilities,
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    let protocol = format!(
        "{}.{:02}",
        capabilities.protocol / 100,
        capabilities.protocol % 100
    );
    if as_json {
        let hex = |codes: &[u16]| -> Vec<String> {
            codes.iter().map(|code| format!("{code:#06x}")).collect()
        };
        return print_json(
            &json!({
                "manufacturer": info.manufacturer,
                "model": info.model,
                "version": info.version,
                "serial": info.serial,
                "protocol": protocol,
                "operations": hex(&info.operations),
                "events": hex(&info.events),
                "standard_properties": hex(&info.properties),
                "sony_properties": hex(&capabilities.properties),
                "sony_controls": hex(&capabilities.controls),
            }),
            out,
        );
    }
    writeln!(out, "Model       {} {}", info.manufacturer, info.model)?;
    writeln!(out, "Version     {}", info.version)?;
    writeln!(out, "Serial      {}", info.serial)?;
    writeln!(out, "Protocol    Sony PTP {protocol}")?;
    writeln!(out, "Operations  {}", info.operations.len())?;
    writeln!(out, "Properties  {}", capabilities.properties.len())?;
    writeln!(out, "Controls    {}", capabilities.controls.len())?;
    Ok(())
}

fn props(
    properties: &Properties,
    args: &PropsArgs,
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    let shown: Vec<&Property> = properties
        .entries
        .iter()
        .filter(|property| matches(property, args))
        .collect();
    if as_json {
        print_json(
            &shown.iter().map(|property| to_json(property)).collect(),
            out,
        )?;
    } else {
        for property in &shown {
            writeln!(
                out,
                "{:#06x}  {:<6}  {:<34}  {}{}",
                property.code,
                property.access().label(),
                property.name().unwrap_or("?"),
                property.current,
                summary(&property.choices)
            )?;
        }
        let named = properties
            .entries
            .iter()
            .filter(|property| property.name().is_some())
            .count();
        let total = properties.entries.len();
        writeln!(
            out,
            "\n{} shown; camera reports {total}, {named} named, {} unknown",
            shown.len(),
            total - named
        )?;
    }
    properties.problem.as_ref().map_or(Ok(()), |problem| {
        Err(Error::Protocol(format!("list is incomplete: {problem}")))
    })
}

fn matches(property: &Property, args: &PropsArgs) -> bool {
    let name = property.name();
    let text = format!("{:#06x} {}", property.code, name.unwrap_or_default()).to_lowercase();
    let wanted = args
        .filter
        .as_ref()
        .is_none_or(|filter| text.contains(&filter.to_lowercase()));
    wanted && !(args.unknown && name.is_some())
}

fn summary(choices: &Choices) -> String {
    match choices {
        Choices::Unspecified => String::new(),
        Choices::Range { min, max, step } => format!("  ({min}..{max} step {step})"),
        Choices::List { settable, .. } => format!("  ({} choices)", settable.len()),
    }
}

fn to_json(property: &Property) -> Json {
    let list = |values: &[Value]| values.iter().map(value_json).collect::<Json>();
    let choices = match &property.choices {
        Choices::Unspecified => Json::Null,
        Choices::Range { min, max, step } => json!({
            "min": value_json(min), "max": value_json(max), "step": value_json(step),
        }),
        Choices::List { settable, reported } => json!({
            "settable": list(settable), "reported": list(reported),
        }),
    };
    json!({
        "code": format!("{:#06x}", property.code),
        "name": property.name(),
        "datatype": format!("{:#06x}", property.datatype),
        "access": property.access().label(),
        "access_flag": property.access_flag,
        "enabled_flag": property.enabled_flag,
        "default": value_json(&property.default),
        "current": value_json(&property.current),
        "choices": choices,
    })
}

/// Integers beyond 64 bits become strings, since JSON readers cannot hold them.
fn value_json(value: &Value) -> Json {
    match value {
        Value::Unsigned(number) => {
            u64::try_from(*number).map_or_else(|_| Json::from(number.to_string()), Json::from)
        }
        Value::Signed(number) => {
            i64::try_from(*number).map_or_else(|_| Json::from(number.to_string()), Json::from)
        }
        Value::Text(text) => Json::from(text.as_str()),
        Value::List(values) => values.iter().map(value_json).collect(),
    }
}

fn print_json(value: &Json, out: &mut impl Write) -> Result<()> {
    writeln!(out, "{value:#}")?;
    Ok(())
}

#[cfg(test)]
mod tests;
