use std::{
    collections::HashMap,
    error::Error,
    io::{self, IsTerminal, Write},
    thread,
    time::Duration,
};

use appled::ipsw::{Client, Device, Firmware, FirmwareKind, ReleaseDay, is_model_number};
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use serde::Serialize;

use crate::{platform, update};
use filter::Filter;

mod auth;
mod filter;
mod icloud;
mod install;
mod mcp;
mod scan;
mod tui;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Run `appled` without a command for the full-screen interface."
)]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// Print JSON instead of a table
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Show Apple devices on USB and Wi-Fi, updating live as they come and go
    Scan {
        /// List the devices once and exit, as also happens with --json or when piped
        #[arg(long)]
        once: bool,
        /// With --once, how long to listen for devices on the network
        #[arg(long, value_name = "SECONDS", default_value_t = 4)]
        time: u64,
        #[command(flatten)]
        filter: Filter,
    },
    /// List and manage the devices of your iCloud account
    Icloud {
        /// Profiles to use, e.g. 1 or 1,2 or an account or all
        #[arg(long, global = true, value_delimiter = ',')]
        profile: Vec<String>,
        #[command(subcommand)]
        command: icloud::Command,
    },
    /// Download and install iTunes, iCloud or only the device driver (Windows)
    Install(install::Options),
    /// List Apple devices, optionally only those matching a search
    Devices {
        /// Part of a name or identifier, e.g. "iphone 13"
        search: Option<String>,
        #[command(flatten)]
        filter: Filter,
    },
    /// Find out which device you have from the "A" number printed on it
    Identify {
        /// Model number, e.g. A2483 (Settings > General > About > Model Number)
        model_number: String,
    },
    /// List every software update for a device
    Updates {
        /// Name, identifier or model number, e.g. "iPhone 13 Pro", iPhone14,2 or A2483
        device: String,
        /// Kind of update to list
        #[arg(long = "type", value_enum, default_value_t = Kind::All)]
        kind: Kind,
        /// Only updates Apple still signs, i.e. that can still be installed
        #[arg(long)]
        signed: bool,
    },
    /// List recent releases across all Apple platforms
    Releases {
        /// Number of release days to show
        #[arg(long, default_value_t = 10)]
        days: usize,
        #[command(flatten)]
        filter: Filter,
    },
    /// Let AI apps such as Claude look up devices and updates, as an MCP server
    Mcp,
    /// Print the devices as lines of JSON, for the Linux version of appled in WSL
    #[command(hide = true)]
    DetectStream,
    /// Update appled itself to the latest version
    Update {
        /// Only report whether a new version is available
        #[arg(long)]
        check: bool,
    },
    /// Show the platform this binary was built for and where it keeps its config
    Info,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Kind {
    All,
    /// Full restore images
    Ipsw,
    /// Over-the-air updates
    Ota,
}

impl Cli {
    pub fn run(self) -> Result<()> {
        let json = self.json;
        let client = Client::new();
        let Some(command) = self.command else {
            if io::stdin().is_terminal() && io::stdout().is_terminal() {
                return tui::run();
            }
            return Ok(Self::command().print_help()?);
        };
        match command {
            Command::Scan { once, time, filter } => {
                if once || json || !io::stdout().is_terminal() {
                    scan::once(&client, Duration::from_secs(time), &filter, json)
                } else {
                    scan::live(&client, &filter)
                }
            }
            Command::Icloud { profile, command } => icloud::run(command, &profile, json),
            Command::Install(options) => install::run(&client, options, json),
            Command::Devices { search, filter } => {
                devices(&client, search.as_deref(), &filter, json)
            }
            Command::Identify { model_number } => identify(&client, model_number.trim(), json),
            Command::Updates {
                device,
                kind,
                signed,
            } => updates(&client, device.trim(), kind, signed, json),
            Command::Releases { days, filter } => releases(&client, days, &filter, json),
            Command::Mcp => mcp::run(&client),
            Command::DetectStream => scan::stream(),
            Command::Update { check } => update(check, json),
            Command::Info => info(json),
        }
    }
}

fn devices(client: &Client, search: Option<&str>, filter: &Filter, json: bool) -> Result<()> {
    let mut devices = client.devices()?;
    devices.retain(|device| filter.allows_identifier(Some(&device.identifier)));
    if let Some(search) = search {
        devices.retain(|device| matches_search(device, search));
        if devices.is_empty() {
            return Err(format!("no device matches {search:?}").into());
        }
    }
    if json {
        return print_json(&devices);
    }
    print_table(
        ["IDENTIFIER", "NAME"],
        devices.into_iter().map(|d| [d.identifier, d.name]),
    )
}

fn identify(client: &Client, model_number: &str, json: bool) -> Result<()> {
    let device = identified(client, model_number)?;
    if json {
        return print_json(&device);
    }
    print_table(["IDENTIFIER", "NAME"], [[device.identifier, device.name]])
}

fn identified(client: &Client, model_number: &str) -> Result<Device> {
    if !is_model_number(model_number) {
        return Err(format!("{model_number:?} is not an \"A\" number such as A2483").into());
    }
    find_device(client, model_number)
}

fn updates(client: &Client, query: &str, kind: Kind, signed: bool, json: bool) -> Result<()> {
    #[derive(Serialize)]
    struct Output<'a> {
        #[serde(flatten)]
        device: &'a Device,
        #[serde(skip_serializing_if = "Option::is_none")]
        ipsw: Option<Vec<Firmware>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ota: Option<Vec<Firmware>>,
    }

    let device = find_device(client, query)?;
    let (ipsw, ota) = fetch_updates(client, &device, kind, signed)?;
    if json {
        return print_json(&Output {
            device: &device,
            ipsw,
            ota,
        });
    }

    writeln!(io::stdout(), "{} ({})", device.name, device.identifier)?;
    let mut any = false;
    for (kind, firmwares) in [(FirmwareKind::Ipsw, ipsw), (FirmwareKind::Ota, ota)] {
        let builds = group_by_build(firmwares.as_deref().unwrap_or_default());
        if builds.is_empty() {
            continue;
        }
        any = true;
        let title = match kind {
            FirmwareKind::Ipsw => "Restore images (IPSW)",
            FirmwareKind::Ota => "Over-the-air updates (OTA)",
        };
        writeln!(io::stdout(), "\n{title}: {}", builds.len())?;
        print_table(BUILD_HEADER, builds.iter().map(Build::row))?;
    }
    if !any {
        writeln!(io::stdout(), "\nNo matching updates.")?;
    }
    Ok(())
}

type Updates = Option<Vec<Firmware>>;

/// The restore images and over-the-air updates, each only if `kind` includes them
fn fetch_updates(
    client: &Client,
    device: &Device,
    kind: Kind,
    signed: bool,
) -> Result<(Updates, Updates)> {
    let fetch = |wanted: bool, kind| -> appled::ipsw::Result<Option<Vec<Firmware>>> {
        if !wanted {
            return Ok(None);
        }
        let mut firmwares = client.firmwares(&device.identifier, kind)?.firmwares;
        firmwares.retain(|firmware| firmware.signed || !signed);
        Ok(Some(firmwares))
    };
    let (ipsw, ota) = thread::scope(|scope| {
        let ota = scope.spawn(|| fetch(kind != Kind::Ipsw, FirmwareKind::Ota));
        let ipsw = fetch(kind != Kind::Ota, FirmwareKind::Ipsw);
        (ipsw, ota.join().expect("the OTA request panicked"))
    });
    Ok((ipsw?, ota?))
}

fn releases(client: &Client, days: usize, filter: &Filter, json: bool) -> Result<()> {
    let release_days = fetch_releases(client, days, filter)?;
    if json {
        return print_json(&release_days);
    }
    if release_days.is_empty() {
        println!("ipsw.me lists no such releases.");
        return Ok(());
    }
    print_table(
        ["DATE", "RELEASE", "FILES"],
        release_days.into_iter().flat_map(|day| {
            let date = day.date;
            day.releases
                .into_iter()
                .map(move |r| [date.clone(), r.label(), r.count.to_string()])
        }),
    )
}

fn fetch_releases(client: &Client, days: usize, filter: &Filter) -> Result<Vec<ReleaseDay>> {
    let mut release_days = client.releases()?;
    for day in &mut release_days {
        day.releases
            .retain(|release| filter.allows_systems(&release.systems));
    }
    release_days.retain(|day| !day.releases.is_empty());
    release_days.truncate(days);
    Ok(release_days)
}

fn update(check: bool, json: bool) -> Result<()> {
    #[derive(Serialize)]
    struct Output {
        current: String,
        latest: String,
        update_available: bool,
        updated: bool,
    }

    let updater = update::Updater::new()?;
    let newer = updater.is_newer();
    let updated = newer && !check;
    if updated {
        if !json {
            writeln!(io::stdout(), "Downloading appled {}...", updater.latest())?;
        }
        updater.install()?;
    }

    let (current, latest) = (update::current(), updater.latest());
    if json {
        return print_json(&Output {
            current: current.to_string(),
            latest: latest.to_string(),
            update_available: newer,
            updated,
        });
    }
    let mut out = io::stdout();
    if updated {
        writeln!(out, "Updated appled {current} -> {latest}")?;
    } else if newer {
        writeln!(
            out,
            "appled {latest} is available (you have {current}); run `appled update`"
        )?;
    } else {
        writeln!(out, "appled {current} is up to date")?;
    }
    Ok(())
}

fn info(json: bool) -> Result<()> {
    #[derive(Serialize)]
    struct Info {
        os: &'static str,
        arch: &'static str,
        config: String,
    }

    let config = platform::config_dir().ok_or("could not determine the config directory")?;
    let info = Info {
        os: platform::NAME,
        arch: std::env::consts::ARCH,
        config: config.display().to_string(),
    };
    if json {
        return print_json(&info);
    }
    let mut out = io::stdout().lock();
    writeln!(out, "os:     {}", info.os)?;
    writeln!(out, "arch:   {}", info.arch)?;
    writeln!(out, "config: {}", info.config)?;
    Ok(())
}

/// Resolves a model number, identifier or name to one device.
fn find_device(client: &Client, query: &str) -> Result<Device> {
    let devices = client.devices()?;
    if is_model_number(query) {
        let identifier = client.identify(query).map_err(|err| match err {
            appled::ipsw::Error::Api(_) => format!(
                "ipsw.me has no device for model number {query}; \
                 try its name with `appled devices <SEARCH>`"
            )
            .into(),
            err => Box::<dyn Error>::from(err),
        })?;
        return Ok(devices
            .into_iter()
            .find(|device| device.identifier == identifier)
            .unwrap_or_else(|| Device {
                name: identifier.clone(),
                identifier,
                boards: Vec::new(),
            }));
    }
    select_device(devices, query)
}

/// An exact identifier or name wins; otherwise the search must match one device.
fn select_device(devices: Vec<Device>, query: &str) -> Result<Device> {
    if let Some(device) = devices
        .iter()
        .find(|d| d.identifier.eq_ignore_ascii_case(query))
    {
        return Ok(device.clone());
    }
    let mut matches: Vec<Device> = devices
        .iter()
        .filter(|d| d.name.eq_ignore_ascii_case(query))
        .cloned()
        .collect();
    if matches.is_empty() {
        matches = devices;
        matches.retain(|device| matches_search(device, query));
    }
    match matches.len() {
        0 => Err(format!("no device matches {query:?}; see `appled devices`").into()),
        1 => Ok(matches.remove(0)),
        count => {
            let mut message = format!("{query:?} matches {count} devices; use an identifier:");
            for device in matches.iter().take(20) {
                message += &format!("\n  {:<18} {}", device.identifier, device.name);
            }
            if count > 20 {
                message += &format!("\n  ... and {} more", count - 20);
            }
            Err(message.into())
        }
    }
}

/// Whether every word of `search` occurs in the device's name or identifier.
fn matches_search(device: &Device, search: &str) -> bool {
    let text = format!("{} {}", device.name, device.identifier).to_lowercase();
    search
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// One build, which for OTA covers a file per version it can be installed from.
struct Build<'a> {
    version: String,
    build: &'a str,
    released: Option<&'a str>,
    signed: bool,
    files: usize,
    max_size: u64,
}

const BUILD_HEADER: [&str; 6] = [
    "VERSION", "BUILD", "RELEASED", "SIGNED", "FILES", "MAX SIZE",
];

impl Build<'_> {
    fn row(&self) -> [String; 6] {
        [
            self.version.clone(),
            self.build.to_owned(),
            self.released.unwrap_or("-").to_owned(),
            if self.signed { "yes" } else { "no" }.to_owned(),
            self.files.to_string(),
            format!("{:.2} GB", self.max_size as f64 / 1e9),
        ]
    }
}

/// Groups by version, build and release type, keeping the API's newest-first order.
fn group_by_build(firmwares: &[Firmware]) -> Vec<Build<'_>> {
    let mut builds: Vec<Build> = Vec::new();
    let mut index = HashMap::new();
    for firmware in firmwares {
        let mut version = firmware.display_version().to_owned();
        if let Some(kind) = firmware.releasetype.as_deref().filter(|k| !k.is_empty()) {
            version += &format!(" {kind}");
        }
        let position = *index
            .entry((version.clone(), firmware.buildid.as_str()))
            .or_insert_with(|| {
                builds.push(Build {
                    version,
                    build: &firmware.buildid,
                    released: None,
                    signed: false,
                    files: 0,
                    max_size: 0,
                });
                builds.len() - 1
            });
        let build = &mut builds[position];
        build.files += 1;
        build.signed |= firmware.signed;
        build.max_size = build.max_size.max(firmware.filesize);
        if build.released.is_none() {
            // Just the day of an RFC 3339 timestamp.
            build.released = firmware.releasedate.as_deref().and_then(|d| d.get(..10));
        }
    }
    builds
}

fn print_json(value: &impl Serialize) -> Result<()> {
    let mut out = io::stdout().lock();
    let text = serde_json::to_string_pretty(value)?;
    writeln!(out, "{text}")?;
    Ok(())
}

fn print_table<const N: usize>(
    header: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) -> Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in format_table(header, rows) {
        writeln!(out, "{line}")?;
    }
    out.flush()?;
    Ok(())
}

fn format_table<const N: usize>(
    header: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) -> Vec<String> {
    let mut table = vec![header.map(str::to_owned)];
    table.extend(rows.into_iter().map(|row| row.map(|cell| printable(&cell))));
    let widths: [usize; N] = std::array::from_fn(|i| {
        table
            .iter()
            .map(|r| r[i].chars().count())
            .max()
            .unwrap_or(0)
    });
    table
        .iter()
        .map(|row| {
            let line: Vec<String> = row
                .iter()
                .zip(widths)
                .map(|(cell, width)| format!("{cell:<width$}"))
                .collect();
            line.join("  ").trim_end().to_owned()
        })
        .collect()
}

/// Names come from devices and networks; this keeps them from controlling the terminal.
fn printable(text: &str) -> String {
    text.replace(char::is_control, " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Vec<Device> {
        [
            ("iPhone 13 Pro", "iPhone14,2"),
            ("iPhone 13 Pro Max", "iPhone14,3"),
            ("Apple Watch Ultra", "Watch6,18"),
        ]
        .map(|(name, identifier)| Device {
            name: name.into(),
            identifier: identifier.into(),
            boards: Vec::new(),
        })
        .into()
    }

    #[test]
    fn exact_name_beats_partial_matches() {
        let device = select_device(catalog(), "iphone 13 pro").unwrap();
        assert_eq!(device.identifier, "iPhone14,2");
    }

    #[test]
    fn finds_by_identifier_and_by_unique_search() {
        for query in ["watch6,18", "ultra watch"] {
            let device = select_device(catalog(), query).unwrap();
            assert_eq!(device.identifier, "Watch6,18");
        }
    }

    #[test]
    fn ambiguous_search_lists_the_candidates() {
        let message = select_device(catalog(), "iphone").unwrap_err().to_string();
        assert!(message.contains("iPhone14,2") && message.contains("iPhone14,3"));
        assert!(select_device(catalog(), "pixel").is_err());
    }
}
