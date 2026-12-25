//! Command-line interface.

use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use clap::{Args, Parser, Subcommand};
use serde_json::{Value as Json, json};

use crate::{
    capture::{self, Saved},
    config::Config,
    history::History,
    learn::{self, Learned},
    ptp::{DeviceInfo, Error, Result, Session, Value, Wire},
    settings::{self, Change, Outcome, SETTINGS, Setting},
    sony::{self, Access, Capabilities, Choices, Properties, Property},
    usb::{self, Listing},
    watch::{self, Event},
};

const SONY_VENDOR: u16 = 0x054C;
const WATCH_INTERVAL: Duration = Duration::from_millis(200);
/// Set by Ctrl-C, so that `watch` can close its session properly.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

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
    /// Show settings: all of them, or only the named ones
    Get {
        /// Setting names, such as `iso`
        names: Vec<String>,
    },
    /// Change settings, such as `cdb set iso=800 aperture=2.8`
    Set {
        /// Settings and their new values
        #[arg(required = true, value_name = "NAME=VALUE", value_parser = assignment)]
        assignments: Vec<(String, String)>,
        /// Only show what would change
        #[arg(long)]
        dry_run: bool,
    },
    /// Show the values a setting accepts
    Explain {
        /// Setting name, such as `iso`
        name: String,
    },
    /// Save, compare and apply the camera's settings as a file
    #[command(subcommand)]
    Config(ConfigCommand),
    /// Keep named groups of settings
    #[command(subcommand)]
    Preset(PresetCommand),
    /// Show the changes made by cdb
    History,
    /// Reverse the last change made by cdb
    Undo {
        /// Only show what would change
        #[arg(long)]
        dry_run: bool,
    },
    /// Show every property the camera reports
    Props(PropsArgs),
    /// Print properties as they change, until Ctrl-C
    Watch {
        /// Only properties whose name or code contains this text
        filter: Option<String>,
        /// Stop after this many seconds
        #[arg(long)]
        seconds: Option<u64>,
    },
    /// Name unknown properties by changing settings on the camera
    Learn,
    /// Take photos and copy them to the computer
    Shoot(ShootArgs),
    /// Copy photos to the computer as they are taken, until Ctrl-C
    Tether {
        /// Directory for the photos
        #[arg(default_value = ".")]
        directory: PathBuf,
        /// Stop after this many seconds
        #[arg(long)]
        seconds: Option<u64>,
    },
}

#[derive(Debug, Subcommand)]
enum ConfigCommand {
    /// Write the camera's current settings to a file
    Save {
        #[arg(default_value = "camera.toml")]
        file: PathBuf,
    },
    /// Show how the camera differs from a file
    Diff {
        #[arg(default_value = "camera.toml")]
        file: PathBuf,
    },
    /// Change the camera to match a file
    Apply {
        #[arg(default_value = "camera.toml")]
        file: PathBuf,
        /// Only show what would change
        #[arg(long)]
        dry_run: bool,
    },
    /// Copy the camera's own settings file, without changing the camera
    Export {
        #[arg(default_value = "camera-settings.dat")]
        file: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum PresetCommand {
    /// Save the named settings, or all of them, as a preset
    Save {
        name: String,
        /// Settings to include, such as `iso aperture`
        settings: Vec<String>,
        /// Overwrite an existing preset
        #[arg(long)]
        replace: bool,
    },
    /// Change the camera to match a preset
    Apply {
        name: String,
        /// Only show what would change
        #[arg(long)]
        dry_run: bool,
    },
    /// List presets
    List,
    /// Print a preset
    Show { name: String },
}

fn assignment(text: &str) -> std::result::Result<(String, String), String> {
    match text.split_once('=') {
        Some((name, value)) if !name.is_empty() && !value.is_empty() => {
            Ok((name.trim().to_owned(), value.trim().to_owned()))
        }
        _ => Err("expected NAME=VALUE, such as iso=800".to_owned()),
    }
}

#[derive(Debug, Args)]
struct PropsArgs {
    /// Only properties whose name or code contains this text
    filter: Option<String>,
    /// Only properties cdb has no name for
    #[arg(long)]
    unknown: bool,
}

#[derive(Debug, Args)]
struct ShootArgs {
    /// Directory for the photos
    #[arg(default_value = ".")]
    directory: PathBuf,
    /// Number of times to press the shutter button
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Seconds from one press to the next
    #[arg(long, default_value_t = 0)]
    every: u64,
    /// Settings for these photos only, such as mode=manual, put back afterwards
    #[arg(long = "with", value_name = "NAME=VALUE", num_args = 1.., value_parser = assignment)]
    with: Vec<(String, String)>,
    /// Save nothing on the cards, for tests that can be repeated. A photo that fails to copy is lost
    #[arg(long)]
    only_computer: bool,
    /// Take one whole Pixel Shift burst. Switch the mode on in the camera's menu first
    #[arg(long, conflicts_with_all = ["count", "every"])]
    pixel_shift: bool,
}

/// Runs the command line and reports failures on stderr.
#[must_use]
pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let stoppable = matches!(
        cli.command,
        Command::Watch { .. } | Command::Shoot(_) | Command::Tether { .. }
    );
    if stoppable
        && let Err(error) = ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::Relaxed))
    {
        eprintln!("cdb: cannot handle Ctrl-C: {error}");
    }
    let result = home().and_then(|home| {
        run(
            &cli,
            &home,
            &mut io::stdin().lock(),
            &mut io::stdout().lock(),
        )
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cdb: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Directory for presets and history: `$CDB_HOME`, or `.cdb` in the home directory.
fn home() -> Result<PathBuf> {
    env::var_os("CDB_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".cdb")))
        .ok_or_else(|| failure("cannot find the home directory; set CDB_HOME"))
}

fn run(cli: &Cli, home: &Path, input: &mut impl BufRead, out: &mut impl Write) -> Result<()> {
    match &cli.command {
        Command::History => return show_history(home, cli.json, out),
        Command::Preset(PresetCommand::List) => return list_presets(home, out),
        Command::Preset(PresetCommand::Show { name }) => {
            write!(out, "{}", load(&preset_path(home, name)?)?.render())?;
            return Ok(());
        }
        _ => {}
    }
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
    query(connection, cli, home, input, out)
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

fn query<W: Wire>(
    wire: W,
    cli: &Cli,
    home: &Path,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<()> {
    let mut session = Session::open(wire)?;
    let result = answer(&mut session, cli, home, input, out);
    // Close even after a failure, but report the first error.
    let closed = session.close();
    result.and(closed)
}

fn answer<W: Wire>(
    session: &mut Session<W>,
    cli: &Cli,
    home: &Path,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<()> {
    let info = session.device_info()?;
    let capabilities = sony::connect(session)?;
    let learned = Learned::load(home)?;
    match &cli.command {
        Command::Info => return show_info(&info, &capabilities, cli.json, out),
        Command::Watch { filter, seconds } => {
            let limit = seconds.map(Duration::from_secs);
            return watch(session, &learned, filter.as_deref(), limit, cli.json, out);
        }
        Command::Learn => return learn::run(session, learned, input, out),
        _ => {}
    }
    let properties = sony::properties(session)?;
    let mut editor = Editor {
        session,
        info: &info,
        properties: &properties,
        history: History::new(home),
        as_json: cli.json,
    };
    match &cli.command {
        Command::Props(args) => props(&properties, &learned, args, cli.json, out),
        Command::Get { names } => get(&properties, names, cli.json, out),
        Command::Explain { name } => explain(&properties, name, cli.json, out),
        Command::Set {
            assignments,
            dry_run,
        } => editor.change(assignments, *dry_run, out),
        Command::Undo { dry_run } => editor.undo(*dry_run, out),
        Command::Config(ConfigCommand::Save { file }) => {
            if file.exists() {
                load(file)?; // Refuse to overwrite anything but a configuration.
            }
            editor.save(&[], file, out)
        }
        Command::Shoot(args) => editor.shoot(args, out),
        Command::Tether { directory, seconds } => {
            editor.prepare_photos(directory, out)?;
            let limit = seconds.map(Duration::from_secs);
            tether(editor.session, directory, limit, cli.json, out)
        }
        Command::Config(ConfigCommand::Export { file }) => {
            export(editor.session, &properties, file, out)
        }
        Command::Config(ConfigCommand::Diff { file }) => editor.match_file(file, true, out),
        Command::Config(ConfigCommand::Apply { file, dry_run }) => {
            editor.match_file(file, *dry_run, out)
        }
        Command::Preset(PresetCommand::Save {
            name,
            settings,
            replace,
        }) => {
            let path = preset_path(home, name)?;
            if path.exists() && !replace {
                return Err(failure(&format!(
                    "preset \"{name}\" exists; use --replace to overwrite it"
                )));
            }
            editor.save(settings, &path, out)
        }
        Command::Preset(PresetCommand::Apply { name, dry_run }) => {
            editor.match_file(&preset_path(home, name)?, *dry_run, out)
        }
        // Handled before a camera is needed.
        Command::Devices
        | Command::Info
        | Command::Watch { .. }
        | Command::Learn
        | Command::History
        | Command::Preset(PresetCommand::List | PresetCommand::Show { .. }) => Ok(()),
    }
}

/// The setting for where photos go: the cards, the computer or both.
const SAVE_TO: &str = "save-to";

/// Commands that compare or change settings on an open camera.
struct Editor<'a, W> {
    session: &'a mut Session<W>,
    info: &'a DeviceInfo,
    properties: &'a Properties,
    history: History,
    as_json: bool,
}

impl<W: Wire> Editor<'_, W> {
    fn change(
        &mut self,
        wanted: &[(String, String)],
        dry_run: bool,
        out: &mut impl Write,
    ) -> Result<()> {
        let outcome = self.apply(wanted, dry_run, out)?;
        self.history.record(&self.info.serial, &outcome.applied)?;
        finish(&outcome)
    }

    /// Applies what differs and reports it. Records nothing, except when the
    /// connection fails halfway, because then the changes would be forgotten.
    fn apply(
        &mut self,
        wanted: &[(String, String)],
        dry_run: bool,
        out: &mut impl Write,
    ) -> Result<Outcome> {
        let changes = settings::plan(self.properties, wanted).map_err(|error| failure(&error))?;
        let mut outcome = Outcome::default();
        if dry_run || changes.is_empty() {
            self.report(&changes, &outcome, out)?;
            return Ok(outcome);
        }
        if let Err(error) = settings::apply(self.session, &changes, &mut outcome) {
            self.history.record(&self.info.serial, &outcome.applied)?;
            self.report(&outcome.applied, &outcome, out)?;
            return Err(error);
        }
        self.report(&outcome.applied, &outcome, out)?;
        Ok(outcome)
    }

    fn report(&self, changes: &[Change], outcome: &Outcome, out: &mut impl Write) -> Result<()> {
        if self.as_json {
            let failed = outcome.failed.iter().map(|failed| {
                let mut json = change_json(&failed.change);
                json["reason"] = Json::from(failed.reason.as_str());
                json
            });
            return print_json(
                &json!({
                    "changes": changes.iter().map(change_json).collect::<Json>(),
                    "failed": failed.collect::<Json>(),
                }),
                out,
            );
        }
        for Change { name, from, to } in changes {
            writeln!(out, "{name}: {from} -> {to}")?;
        }
        for failed in &outcome.failed {
            let Change { name, from, to } = &failed.change;
            writeln!(out, "{name}: {from} -> {to} FAILED: {}", failed.reason)?;
        }
        if changes.is_empty() && outcome.failed.is_empty() {
            writeln!(out, "nothing to change")?;
        }
        Ok(())
    }

    /// Makes sure photos go both to the cards and to the computer, so that a lost
    /// connection cannot lose one, and that the directory exists.
    fn prepare_photos(&mut self, directory: &Path, out: &mut impl Write) -> Result<()> {
        fs::create_dir_all(directory)?;
        let both = [(SAVE_TO.to_owned(), "both".to_owned())];
        if get_setting(self.properties, SAVE_TO).as_deref() == Some("both") {
            return Ok(());
        }
        self.change(&both, false, out)
    }

    fn shoot(&mut self, args: &ShootArgs, out: &mut impl Write) -> Result<()> {
        // Checked again before each press, but this comes before any change.
        capture::pixel_shift::expect(self.properties, args.pixel_shift)?;
        let directory = &args.directory;
        let mut with = args.with.clone();
        if args.only_computer {
            if with.iter().any(|(name, _)| name == SAVE_TO) {
                return Err(failure("use either --only-computer or --with save-to"));
            }
            fs::create_dir_all(directory)?;
            with.push((SAVE_TO.to_owned(), "computer".to_owned()));
        } else {
            self.prepare_photos(directory, out)?;
        }
        let as_json = self.as_json;
        let mut take = |session: &mut Session<W>| {
            if args.pixel_shift {
                shoot_burst(session, directory, as_json, out)
            } else {
                let every = Duration::from_secs(args.every);
                shoot(session, directory, args.count, every, as_json, out)
            }
        };
        if with.is_empty() {
            take(self.session)
        } else {
            settings::during(self.session, &with, take)
        }
    }

    fn undo(&mut self, dry_run: bool, out: &mut impl Write) -> Result<()> {
        let mut entries = self.history.entries()?;
        let index = entries
            .iter()
            .rposition(|entry| entry.serial == self.info.serial)
            .ok_or_else(|| failure("nothing to undo for this camera"))?;
        let wanted: Vec<_> = entries[index]
            .changes
            .iter()
            .map(|change| (change.name.clone(), change.from.clone()))
            .collect();
        let outcome = self.apply(&wanted, dry_run, out)?;
        if dry_run {
            return Ok(());
        }
        // Keep what could not be undone, so it can be tried again.
        entries[index]
            .changes
            .retain(|change| outcome.failed.iter().any(|f| f.change.name == change.name));
        if entries[index].changes.is_empty() {
            entries.remove(index);
        }
        self.history.replace(&entries)?;
        finish(&outcome)
    }

    fn save(&self, only: &[String], path: &Path, out: &mut impl Write) -> Result<()> {
        let config = Config::capture(&self.info.model, self.properties, only)?;
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        fs::write(path, config.render())?;
        writeln!(
            out,
            "saved {} settings to {}",
            config.settings.len(),
            path.display()
        )?;
        Ok(())
    }

    fn match_file(&mut self, path: &Path, dry_run: bool, out: &mut impl Write) -> Result<()> {
        let config = load(path)?;
        if config.camera != self.info.model {
            return Err(failure(&format!(
                "{} is for {}, but this camera is {}",
                path.display(),
                config.camera,
                self.info.model
            )));
        }
        self.change(&config.settings, dry_run, out)
    }
}

/// Copies the camera's settings file, never overwriting an existing file.
fn export<W: Wire>(
    session: &mut Session<W>,
    properties: &Properties,
    path: &Path,
    out: &mut impl Write,
) -> Result<()> {
    let data = sony::settings_file(session, properties)?;
    fs::File::create_new(path)
        .and_then(|mut target| target.write_all(&data))
        .map_err(|error| failure(&format!("{}: {error}", path.display())))?;
    writeln!(out, "saved {} bytes to {}", data.len(), path.display())?;
    Ok(())
}

fn finish(outcome: &Outcome) -> Result<()> {
    match outcome.failed.len() {
        0 => Ok(()),
        count => Err(failure(&format!("{count} settings were not changed"))),
    }
}

fn change_json(change: &Change) -> Json {
    json!({"name": change.name, "from": change.from, "to": change.to})
}

fn load(path: &Path) -> Result<Config> {
    fs::read_to_string(path)
        .and_then(|text| Config::parse(&text))
        .map_err(|error| failure(&format!("{}: {error}", path.display())))
}

fn preset_path(home: &Path, name: &str) -> Result<PathBuf> {
    let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if name.is_empty() || !name.chars().all(valid) {
        return Err(failure(
            "a preset name may contain only letters, digits, - and _",
        ));
    }
    Ok(home.join("presets").join(format!("{name}.toml")))
}

fn list_presets(home: &Path, out: &mut impl Write) -> Result<()> {
    let directory = match fs::read_dir(home.join("presets")) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        directory => directory?,
    };
    let mut names = Vec::new();
    for entry in directory {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "toml")
        {
            names.extend(path.file_stem().map(|n| n.to_string_lossy().into_owned()));
        }
    }
    names.sort();
    for name in names {
        writeln!(out, "{name}")?;
    }
    Ok(())
}

fn show_history(home: &Path, as_json: bool, out: &mut impl Write) -> Result<()> {
    let entries = History::new(home).entries()?;
    if as_json {
        let entries = entries.iter().map(|entry| {
            let changes: Json = entry.changes.iter().map(change_json).collect();
            json!({"time": entry.time, "serial": entry.serial, "changes": changes})
        });
        return print_json(&entries.collect(), out);
    }
    for (index, entry) in entries.iter().rev().enumerate() {
        writeln!(out, "{} back:", index + 1)?;
        for Change { name, from, to } in &entry.changes {
            writeln!(out, "  {name}: {from} -> {to}")?;
        }
    }
    Ok(())
}

/// Finds a setting and its property on this camera.
fn lookup<'a>(properties: &'a Properties, name: &str) -> Result<(&'static Setting, &'a Property)> {
    let setting = settings::find(name).ok_or_else(|| {
        failure(&format!(
            "unknown setting \"{name}\"; `cdb get` lists the known ones"
        ))
    })?;
    let property = properties
        .get(setting.code)
        .ok_or_else(|| failure(&format!("this camera has no setting \"{name}\"")))?;
    Ok((setting, property))
}

fn get(
    properties: &Properties,
    names: &[String],
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    let found: Vec<_> = if names.is_empty() {
        SETTINGS
            .iter()
            .filter_map(|setting| Some((setting, properties.get(setting.code)?)))
            .collect()
    } else {
        names
            .iter()
            .map(|name| lookup(properties, name))
            .collect::<Result<_>>()?
    };
    if as_json {
        let map: serde_json::Map<_, _> = found
            .iter()
            .map(|(setting, property)| {
                let value = setting.format(&property.current);
                let json = json!({"value": value, "access": property.access().label()});
                (setting.name.to_owned(), json)
            })
            .collect();
        return print_json(&Json::from(map), out);
    }
    if let [(setting, property)] = found[..] {
        writeln!(out, "{}", setting.format(&property.current))?;
        return Ok(());
    }
    for (setting, property) in found {
        let note = if property.access() == Access::Writable {
            ""
        } else {
            "  (locked)"
        };
        writeln!(
            out,
            "{:<28} {}{note}",
            setting.name,
            setting.format(&property.current)
        )?;
    }
    Ok(())
}

fn explain(properties: &Properties, name: &str, as_json: bool, out: &mut impl Write) -> Result<()> {
    let (setting, property) = lookup(properties, name)?;
    let value = setting.format(&property.current);
    let choices = setting.choices(property);
    if as_json {
        return print_json(
            &json!({
                "name": setting.name,
                "code": format!("{:#06x}", setting.code),
                "value": value,
                "access": property.access().label(),
                "choices": choices,
            }),
            out,
        );
    }
    writeln!(
        out,
        "{} is {value} (property {:#06x})",
        setting.name, setting.code
    )?;
    if property.access() != Access::Writable {
        writeln!(
            out,
            "It cannot be changed now: the camera's mode or another setting locks it."
        )?;
    }
    for choice in choices {
        writeln!(out, "  {choice}")?;
    }
    Ok(())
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

fn get_setting(properties: &Properties, name: &str) -> Option<String> {
    let (setting, property) = lookup(properties, name).ok()?;
    Some(setting.format(&property.current))
}

fn show_photo(photo: &Saved, as_json: bool, out: &mut impl Write) -> io::Result<()> {
    let path = photo.path.display();
    if as_json {
        let json = json!({"file": path.to_string(), "bytes": photo.bytes});
        writeln!(out, "{json}")?;
    } else {
        let tenths = photo.bytes / 100_000;
        writeln!(out, "{path}  ({}.{} MB)", tenths / 10, tenths % 10)?;
    }
    out.flush()
}

fn shoot<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    count: u32,
    every: Duration,
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    let start = Instant::now();
    for index in 0..count {
        let due = every * index;
        while start.elapsed() < due && !INTERRUPTED.load(Ordering::Relaxed) {
            thread::sleep(capture::LOOK_INTERVAL.min(due.saturating_sub(start.elapsed())));
        }
        if INTERRUPTED.load(Ordering::Relaxed) {
            break;
        }
        capture::shoot(session, directory, &mut |photo| {
            show_photo(&photo, as_json, out)
        })?;
    }
    Ok(())
}

fn shoot_burst<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    let stopped = || INTERRUPTED.load(Ordering::Relaxed);
    capture::pixel_shift::shoot(session, directory, &stopped, &mut |photo| {
        show_photo(&photo, as_json, out)
    })
}

/// Copies new photos until the limit, Ctrl-C or an error.
fn tether<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    limit: Option<Duration>,
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    if !as_json {
        writeln!(out, "Ready. Take photos on the camera; Ctrl-C stops.")?;
        out.flush()?;
    }
    let start = Instant::now();
    loop {
        capture::copy_ready(session, directory, &mut |photo| {
            show_photo(&photo, as_json, out)
        })?;
        let over = limit.is_some_and(|limit| start.elapsed() >= limit);
        if over || INTERRUPTED.load(Ordering::Relaxed) {
            return Ok(());
        }
        thread::sleep(capture::LOOK_INTERVAL);
    }
}

/// Prints changes until the limit, Ctrl-C or an error.
fn watch<W: Wire>(
    session: &mut Session<W>,
    learned: &Learned,
    filter: Option<&str>,
    limit: Option<Duration>,
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    let start = Instant::now();
    let mut before = sony::properties(session)?;
    while !INTERRUPTED.load(Ordering::Relaxed) {
        let after = sony::properties(session)?;
        for event in watch::compare(&before, &after) {
            let name = learned.name(event.code);
            if contains(event.code, name, filter) {
                show_event(&event, name, learned, as_json, out)?;
            }
        }
        out.flush()?;
        before = after;
        if limit.is_some_and(|limit| start.elapsed() >= limit) {
            break;
        }
        thread::sleep(WATCH_INTERVAL);
    }
    Ok(())
}

fn show_event(
    event: &Event,
    name: Option<&str>,
    learned: &Learned,
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    let from = learned.describe(event.code, &event.from);
    let to = learned.describe(event.code, &event.to);
    if as_json {
        let json = json!({
            "code": format!("{:#06x}", event.code),
            "name": name,
            "from": from,
            "to": to,
            "access": event.access.label(),
        });
        writeln!(out, "{json}")?;
        return Ok(());
    }
    write!(out, "{:#06x}  {:<30}", event.code, name.unwrap_or("?"))?;
    if event.from != event.to {
        write!(out, "  {from} -> {to}")?;
    }
    if event.access != event.access_before {
        write!(out, "  now {}", event.access.label())?;
    }
    writeln!(out)?;
    Ok(())
}

fn props(
    properties: &Properties,
    learned: &Learned,
    args: &PropsArgs,
    as_json: bool,
    out: &mut impl Write,
) -> Result<()> {
    let shown: Vec<&Property> = properties
        .entries
        .iter()
        .filter(|property| matches(property, learned, args))
        .collect();
    if as_json {
        print_json(
            &shown
                .iter()
                .map(|property| to_json(property, learned))
                .collect(),
            out,
        )?;
    } else {
        for property in &shown {
            writeln!(
                out,
                "{:#06x}  {:<6}  {:<34}  {}{}",
                property.code,
                property.access().label(),
                learned.name(property.code).unwrap_or("?"),
                property.current,
                summary(&property.choices)
            )?;
        }
        let named = properties
            .entries
            .iter()
            .filter(|property| learned.name(property.code).is_some())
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

fn matches(property: &Property, learned: &Learned, args: &PropsArgs) -> bool {
    let name = learned.name(property.code);
    contains(property.code, name, args.filter.as_deref()) && !(args.unknown && name.is_some())
}

fn contains(code: u16, name: Option<&str>, filter: Option<&str>) -> bool {
    let text = format!("{code:#06x} {}", name.unwrap_or_default()).to_lowercase();
    filter.is_none_or(|filter| text.contains(&filter.to_lowercase()))
}

fn summary(choices: &Choices) -> String {
    match choices {
        Choices::Unspecified => String::new(),
        Choices::Range { min, max, step } => format!("  ({min}..{max} step {step})"),
        Choices::List { settable, .. } => format!("  ({} choices)", settable.len()),
    }
}

fn to_json(property: &Property, learned: &Learned) -> Json {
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
        "name": learned.name(property.code),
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
