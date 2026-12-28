//! The command line: its arguments, and one module per group of commands.

use std::{
    io::{self, IsTerminal, Write},
    time::Duration,
};

use appled::ipsw::Client;
use clap::{CommandFactory, Parser, Subcommand};
use serde::Serialize;

use crate::{
    Result,
    catalog::UpdateKind,
    filter::Filter,
    output::{print_json, print_table},
    platform, settings,
    settings::Settings,
    software, tui, update,
};

pub mod auth;
mod catalog;
pub mod icloud;
mod mcp;
mod notify;
mod scan;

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
    Install(software::Options),
    /// List and remove Apple software (Windows)
    Uninstall(software::remove::Options),
    /// Show desktop notifications when devices come or go and Apple releases something
    Notify(notify::Options),
    /// Show or change the settings
    Settings {
        /// Setting to change
        #[arg(requires = "value")]
        name: Option<settings::Name>,
        value: Option<settings::Switch>,
    },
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
        #[arg(long = "type", value_enum, default_value_t = UpdateKind::All)]
        kind: UpdateKind,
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
    /// Show one desktop notification, for the Linux version of appled in WSL
    #[command(hide = true)]
    NotifyShow { title: String, body: String },
    /// Install a new version if one is due
    #[command(hide = true)]
    AutoUpdate,
    /// Update appled itself to the latest version
    Update {
        /// Only report whether a new version is available
        #[arg(long)]
        check: bool,
    },
    /// Show the platform this binary was built for and where it keeps its config
    Info,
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
        if command.is_for_people() && !json && io::stdout().is_terminal() {
            update::auto_in_background();
        }
        match command {
            Command::Scan { once, time, filter } => {
                if once || json || !io::stdout().is_terminal() {
                    scan::once(&client, Duration::from_secs(time), &filter, json)
                } else {
                    scan::live(&client, &filter)
                }
            }
            Command::Icloud { profile, command } => icloud::run(command, &profile, json),
            Command::Install(options) => software::run(&client, options, json),
            Command::Devices { search, filter } => {
                catalog::devices(&client, search.as_deref(), &filter, json)
            }
            Command::Identify { model_number } => {
                catalog::identify(&client, model_number.trim(), json)
            }
            Command::Updates {
                device,
                kind,
                signed,
            } => catalog::updates(&client, device.trim(), kind, signed, json),
            Command::Releases { days, filter } => catalog::releases(&client, days, &filter, json),
            Command::Mcp => mcp::run(&client),
            Command::DetectStream => scan::stream(),
            Command::NotifyShow { title, body } => crate::notify::show(&title, &body),
            Command::AutoUpdate => update::auto().map(drop),
            Command::Uninstall(options) => software::remove::run(&options, json),
            Command::Notify(options) => notify::run(&client, &options),
            Command::Settings { name, value } => change_settings(name.zip(value), json),
            Command::Update { check } => update(check, json),
            Command::Info => info(json),
        }
    }
}

impl Command {
    /// False for commands that programs run, and for updating itself
    fn is_for_people(&self) -> bool {
        !matches!(
            self,
            Self::Mcp
                | Self::DetectStream
                | Self::NotifyShow { .. }
                | Self::AutoUpdate
                | Self::Update { .. }
                | Self::Settings { .. }
        )
    }
}

fn change_settings(change: Option<(settings::Name, settings::Switch)>, json: bool) -> Result<()> {
    let mut settings = Settings::load();
    if let Some((name, switch)) = change {
        settings.set(name, switch == settings::Switch::On);
        settings.save()?;
    }
    if json {
        return print_json(&settings);
    }
    let show = |on: bool| if on { "on" } else { "off" }.to_owned();
    print_table(
        ["SETTING", "VALUE", "ABOUT"],
        [
            [
                "auto-update".into(),
                show(settings.auto_update),
                "install new versions of appled without asking".into(),
            ],
            [
                "notifications".into(),
                show(settings.notifications),
                "show those of the full-screen interface on the desktop too".into(),
            ],
        ],
    )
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
    if newer && !updater.has_file() {
        return Err(format!(
            "appled {} is out, but not yet for this system; try again later",
            updater.latest()
        )
        .into());
    }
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
