use appled::{
    icloud::{Error, FindMy, Profile, Profiles, RemoteDevice, Session, Status},
    jailbreak,
};
use clap::Subcommand;
use serde::Serialize;

use super::auth;
use crate::{
    Result,
    filter::Filter,
    output::{print_json, print_table, printable, prompt},
    platform,
};

#[derive(Subcommand)]
pub enum Command {
    /// Sign in and out, and manage several accounts
    Auth {
        #[command(subcommand)]
        command: auth::Command,
    },
    /// List the devices of your account
    Devices {
        /// Include devices of your family
        #[arg(long)]
        family: bool,
        /// Ask the devices where they are now (takes a few seconds)
        #[arg(long)]
        locate: bool,
        #[command(flatten)]
        filter: Filter,
    },
    /// Play a sound on a device
    Sound {
        /// Device name, or part of it
        device: String,
    },
    /// Show a message on a device
    Message {
        /// Device name, or part of it
        device: String,
        text: String,
        /// Also play a sound
        #[arg(long)]
        sound: bool,
    },
    /// Lock a lost device and show a message with your phone number
    Lost {
        /// Device name, or part of it
        device: String,
        /// Number that a finder can call
        #[arg(long)]
        phone: String,
        #[arg(long, default_value = "This device has been lost. Please call me.")]
        message: String,
        /// Do not ask for confirmation
        #[arg(long)]
        yes: bool,
    },
}

pub fn run(command: Command, selected: &[String], json: bool) -> Result<()> {
    let profiles = profiles()?;
    match command {
        Command::Auth { command } => auth::run(command, &profiles, selected, json),
        Command::Devices {
            family,
            locate,
            filter,
        } => {
            let mut accounts = Vec::new();
            for profile in choose(&profiles, selected)? {
                let mut devices = open(&profiles, &profile)?
                    .devices(family, locate)
                    .map_err(|err| format!("{}: {err}", auth::describe(&profile)))?;
                devices.retain(|device| filter.allows_identifier(device.identifier.as_deref()));
                accounts.push((profile, devices));
            }
            list(&accounts, json)
        }
        Command::Sound { device } => {
            let (mut find_my, device) = find(&profiles, selected, &device)?;
            find_my.play_sound(&device)?;
            println!("Asked {} to play a sound.", label(&device));
            Ok(())
        }
        Command::Message {
            device,
            text,
            sound,
        } => {
            let (mut find_my, device) = find(&profiles, selected, &device)?;
            find_my.show_message(&device, &text, sound)?;
            println!("Sent the message to {}.", label(&device));
            Ok(())
        }
        Command::Lost {
            device,
            phone,
            message,
            yes,
        } => {
            let (mut find_my, device) = find(&profiles, selected, &device)?;
            if !yes {
                println!(
                    "This locks {} and shows your number {phone}. Turn it off again by \
                     entering the passcode on the device.",
                    label(&device)
                );
                if !prompt("Turn on lost mode? [y/N] ")?.eq_ignore_ascii_case("y") {
                    println!("Nothing was changed.");
                    return Ok(());
                }
            }
            find_my.lost_mode(&device, &phone, &message)?;
            println!("Lost mode requested for {}.", label(&device));
            Ok(())
        }
    }
}

fn list(accounts: &[(Profile, Vec<RemoteDevice>)], json: bool) -> Result<()> {
    #[derive(Serialize)]
    struct Output<'a> {
        profile: u32,
        account: Option<&'a str>,
        devices: &'a [RemoteDevice],
    }

    if json {
        let output: Vec<_> = accounts
            .iter()
            .map(|(profile, devices)| Output {
                profile: profile.number,
                account: profile.account.as_deref(),
                devices,
            })
            .collect();
        return print_json(&output);
    }
    for (index, (profile, devices)) in accounts.iter().enumerate() {
        if accounts.len() > 1 {
            let gap = if index > 0 { "\n" } else { "" };
            println!("{gap}{}", auth::describe(profile));
        }
        if devices.is_empty() {
            println!("Find My has no such devices for this account.");
        } else {
            print_devices(devices)?;
        }
    }
    Ok(())
}

fn print_devices(devices: &[RemoteDevice]) -> Result<()> {
    print_table(HEADER, devices.iter().map(row))
}

pub const HEADER: [&str; 6] = [
    "NAME",
    "JAILBREAK",
    "MODEL",
    "STATUS",
    "BATTERY",
    "LOCATION",
];

pub fn row(device: &RemoteDevice) -> [String; 6] {
    [
        device.name.clone().unwrap_or_else(|| "-".into()),
        // Find My does not tell the version.
        device
            .identifier
            .as_deref()
            .and_then(|identifier| jailbreak::availability(identifier, None))
            .map_or_else(|| "-".into(), |jailbreak| jailbreak.to_string()),
        device
            .model
            .clone()
            .or_else(|| device.identifier.clone())
            .unwrap_or_else(|| "-".into()),
        match device.status() {
            Status::Online => "online",
            Status::Offline => "offline",
            Status::Unknown => "unknown",
        }
        .into(),
        battery(device),
        device.location.as_ref().map_or_else(
            || "-".into(),
            |place| {
                let old = if place.is_old == Some(true) {
                    " (old)"
                } else {
                    ""
                };
                format!("{:.5}, {:.5}{old}", place.latitude, place.longitude)
            },
        ),
    ]
}

fn battery(device: &RemoteDevice) -> String {
    match (device.battery_level, device.battery_status.as_deref()) {
        // Devices without a battery report an unknown one at zero.
        (None, _) | (Some(0.0), None | Some("Unknown")) => "-".into(),
        (Some(level), Some("Charging")) => format!("{:.0}% charging", level * 100.0),
        (Some(level), _) => format!("{:.0}%", level * 100.0),
    }
}

/// The profiles meant by `--profile`: numbers, accounts or `all`. Without any,
/// the active one.
pub fn choose(profiles: &Profiles, selected: &[String]) -> Result<Vec<Profile>> {
    let known = profiles.list()?;
    if known.is_empty() {
        return Err(Error::SignInRequired.into());
    }
    let unknown = selected.iter().find(|wanted| {
        !wanted.eq_ignore_ascii_case("all") && !known.iter().any(|profile| is(profile, wanted))
    });
    if let Some(unknown) = unknown {
        return Err(format!("no profile {unknown:?}; see `appled icloud auth profiles`").into());
    }
    Ok(known
        .into_iter()
        .filter(|profile| {
            if selected.is_empty() {
                profile.active
            } else {
                selected
                    .iter()
                    .any(|wanted| wanted.eq_ignore_ascii_case("all") || is(profile, wanted))
            }
        })
        .collect())
}

fn is(profile: &Profile, wanted: &str) -> bool {
    wanted.parse() == Ok(profile.number)
        || profile
            .account
            .as_ref()
            .is_some_and(|account| account.eq_ignore_ascii_case(wanted))
}

pub fn profiles() -> Result<Profiles> {
    let folder = platform::config_dir().ok_or("could not determine the config directory")?;
    Ok(Profiles::new(folder.join("icloud")))
}

pub fn open(profiles: &Profiles, profile: &Profile) -> Result<FindMy> {
    let session = Session::load(&profiles.file(profile.number))?;
    Ok(FindMy::new(session))
}

/// Finds one device in the selected profiles.
fn find(profiles: &Profiles, selected: &[String], query: &str) -> Result<(FindMy, RemoteDevice)> {
    let mut owners = Vec::new();
    let mut all = Vec::new();
    for profile in choose(profiles, selected)? {
        let mut find_my = open(profiles, &profile)?;
        let devices = find_my
            .devices(false, false)
            .map_err(|err| format!("{}: {err}", auth::describe(&profile)))?;
        let ids: Vec<String> = devices.iter().map(|device| device.id.clone()).collect();
        owners.push((find_my, ids));
        all.extend(devices);
    }
    let device = select(all, query)?;
    let (find_my, _) = owners
        .into_iter()
        .find(|(_, ids)| ids.contains(&device.id))
        .expect("the device came from one of the profiles");
    Ok((find_my, device))
}

/// An exact name or ID wins; otherwise the text must match one device.
fn select(devices: Vec<RemoteDevice>, query: &str) -> Result<RemoteDevice> {
    let name = |device: &RemoteDevice| device.name.clone().unwrap_or_default().to_lowercase();
    let query_lower = query.to_lowercase();
    let mut matches: Vec<_> = devices
        .iter()
        .filter(|device| device.id == query || name(device) == query_lower)
        .cloned()
        .collect();
    if matches.is_empty() {
        matches = devices;
        matches.retain(|device| name(device).contains(&query_lower));
    }
    match matches.len() {
        0 => Err(format!("no device matches {query:?}; see `appled icloud devices`").into()),
        1 => Ok(matches.remove(0)),
        count => {
            let mut message = format!(
                "{query:?} matches {count} devices; use the full name, or the id from \
                 `appled icloud devices --json`:"
            );
            for device in &matches {
                message += &format!("\n  {}", label(device));
            }
            Err(message.into())
        }
    }
}

pub fn label(device: &RemoteDevice) -> String {
    let name = device.name.as_deref().unwrap_or("unnamed device");
    printable(&match &device.model {
        Some(model) => format!("{name} ({model})"),
        None => name.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> RemoteDevice {
        serde_json::from_value(serde_json::json!({"id": id, "name": name})).unwrap()
    }

    #[test]
    fn never_guesses_between_devices() {
        let devices = vec![
            device("1", "iPhone"),
            device("2", "iPhone"),
            device("3", "Work iPad"),
        ];
        assert!(select(devices.clone(), "iphone").is_err());
        assert_eq!(select(devices.clone(), "2").unwrap().id, "2");
        assert_eq!(select(devices, "ipad").unwrap().id, "3");
    }
}
