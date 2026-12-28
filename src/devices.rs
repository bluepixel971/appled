//! Follows which devices are present, with their names. Shared by all front ends.

use std::{
    collections::{HashMap, HashSet},
    fmt, thread,
    time::{Duration, Instant},
};

use appled::{
    detect::{Connection, Detected, Mode, Scanner},
    family::{Family, Os},
    ipsw::{Client, Device},
    jailbreak::{self, Availability},
};
use serde::Serialize;

use crate::{filter::Filter, output::printable};

pub const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// How soon to try loading the model names again after a failure
const CATALOG_RETRY: Duration = Duration::from_secs(30);
/// Devices found this soon after the start were there all along.
const SETTLE: Duration = Duration::from_secs(4);
const START_TIMEOUT: Duration = Duration::from_secs(15);
pub const HEADER: [&str; 7] = [
    "CONNECTION",
    "NAME",
    "JAILBREAK",
    "MODEL",
    "OS",
    "MODE",
    "SERIAL / ADDRESS",
];
/// Models that ipsw.me does not list
const OTHER_MODELS: [(&str, &str); 2] = [
    ("AppleTV11,1", "Apple TV 4K (2nd generation)"),
    ("AppleTV14,1", "Apple TV 4K (3rd generation)"),
];

/// The devices present, and warnings about what could not be searched
pub fn find(client: &Client, listen: Duration) -> (Vec<Found>, Vec<String>) {
    let mut scanner = Scanner::new();
    // Starts what takes time in the background.
    scanner.poll();
    let start = Instant::now();
    while !scanner.started() && start.elapsed() < START_TIMEOUT {
        thread::sleep(Duration::from_millis(50));
    }
    thread::sleep(listen);
    let scan = scanner.poll();
    let warnings = scan.warnings.iter().map(ToString::to_string).collect();
    (Names::new(client).resolve(scan.devices), warnings)
}

/// Something to tell the user
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Connected(String),
    Disconnected(String),
    Warning(String),
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connected(device) => write!(f, "+ connected     {device}"),
            Self::Disconnected(device) => write!(f, "- disconnected  {device}"),
            Self::Warning(text) => write!(f, "warning: {text}"),
        }
    }
}

/// Follows which devices come and go.
pub struct Watcher<'a> {
    filter: Filter,
    start: Instant,
    scanner: Scanner,
    names: Names<'a>,
    warned: HashSet<String>,
    present: HashMap<(Connection, String), String>,
}

impl<'a> Watcher<'a> {
    /// Devices that do not pass the filter are neither returned nor logged.
    pub fn new(client: &'a Client, filter: Filter) -> Self {
        Self {
            filter,
            start: Instant::now(),
            scanner: Scanner::new(),
            names: Names::new(client),
            warned: HashSet::new(),
            present: HashMap::new(),
        }
    }

    /// The present devices, and what to log about changes since the last call.
    pub fn poll(&mut self) -> (Vec<Found>, Vec<Event>) {
        if !self.scanner.started() {
            self.start = Instant::now();
        }
        let scan = self.scanner.poll();
        let mut found = self.names.resolve(scan.devices);
        found.retain(|found| found.passes(&self.filter));
        let mut log = Vec::new();
        for warning in scan.warnings {
            if self.warned.insert(warning.clone()) {
                log.push(Event::Warning(warning));
            }
        }
        let now: HashMap<_, _> = found.iter().map(|f| (f.device.key(), f.label())).collect();
        if self.start.elapsed() > SETTLE {
            for (key, label) in &now {
                if !self.present.contains_key(key) {
                    log.push(Event::Connected(label.clone()));
                }
            }
        }
        for (key, label) in &self.present {
            if !now.contains_key(key) {
                log.push(Event::Disconnected(label.clone()));
            }
        }
        self.present = now;
        (found, log)
    }
}

#[derive(Serialize)]
pub struct Found {
    #[serde(flatten)]
    pub device: Detected,
    model: Option<String>,
    family: Option<Family>,
    os: Option<Os>,
}

impl Found {
    pub fn row(&self) -> [String; 7] {
        let device = &self.device;
        let or_dash = |value: Option<&String>| value.map_or("-", String::as_str).to_owned();
        let os = device.os_version.as_ref().map(|version| {
            let name = self.os.map_or_else(String::new, |os| format!("{os} "));
            let build = device.build.as_ref();
            let build = build.map_or_else(String::new, |build| format!(" ({build})"));
            format!("{name}{version}{build}")
        });
        let mode = match device.mode {
            Mode::Normal => "normal",
            Mode::Recovery => "recovery",
            Mode::Dfu => "DFU",
        };
        [
            self.connection().to_owned(),
            or_dash(device.name.as_ref()),
            self.jailbreak()
                .map_or_else(|| "-".into(), |jailbreak| jailbreak.to_string()),
            or_dash(self.model.as_ref().or(device.identifier.as_ref())),
            or_dash(os.as_ref()),
            mode.to_owned(),
            or_dash(device.serial.as_ref().or(device.addresses.first())),
        ]
    }

    /// Whether it can be jailbroken on the version it runs
    fn jailbreak(&self) -> Option<Availability> {
        let version = self.device.os_version.as_deref();
        jailbreak::availability(self.device.identifier.as_deref()?, version)
    }

    pub fn passes(&self, filter: &Filter) -> bool {
        filter.allows_device(self.family, self.os)
    }

    fn label(&self) -> String {
        let name = self.device.name.as_deref();
        let model = self.model.as_deref().or(self.device.identifier.as_deref());
        let what = match (name, model) {
            (Some(name), Some(model)) => format!("{name} ({model})"),
            (Some(one), None) | (None, Some(one)) => one.to_owned(),
            (None, None) => "Apple device".to_owned(),
        };
        printable(&format!("{what} on {}", self.connection()))
    }

    fn connection(&self) -> &'static str {
        match self.device.connection {
            Connection::Usb => "USB",
            Connection::Wifi => "Wi-Fi",
        }
    }
}

/// Finds model names, loading the catalog when first needed. Without a
/// connection to ipsw.me devices are still listed, by identifier.
struct Names<'a> {
    client: &'a Client,
    catalog: Vec<Device>,
    tried: Option<Instant>,
}

impl<'a> Names<'a> {
    fn new(client: &'a Client) -> Self {
        Self {
            client,
            catalog: Vec::new(),
            tried: None,
        }
    }

    fn resolve(&mut self, devices: Vec<Detected>) -> Vec<Found> {
        let needed = devices
            .iter()
            .any(|d| d.identifier.is_some() || d.chip.is_some());
        let may_try = self
            .tried
            .is_none_or(|tried| tried.elapsed() > CATALOG_RETRY);
        if needed && self.catalog.is_empty() && may_try {
            self.catalog = self.client.devices().unwrap_or_default();
            self.tried = Some(Instant::now());
        }
        devices
            .into_iter()
            .map(|device| self.name(device))
            .collect()
    }

    fn name(&self, mut device: Detected) -> Found {
        let known = self
            .catalog
            .iter()
            .find(|known| match (&device.identifier, device.chip) {
                (Some(identifier), _) => known.identifier == *identifier,
                (None, Some(chip)) => known
                    .boards
                    .iter()
                    .any(|board| board.cpid == chip.cpid && board.bdid == chip.bdid),
                (None, None) => false,
            });
        if let Some(known) = known {
            device.identifier = Some(known.identifier.clone());
        }
        let model = known.map(|known| known.name.clone()).or_else(|| {
            let (_, name) = OTHER_MODELS
                .iter()
                .find(|(identifier, _)| Some(*identifier) == device.identifier.as_deref())?;
            Some((*name).to_owned())
        });
        // Without a model, the USB name still tells an old iPod from an iPhone.
        let kind = device.identifier.as_deref().or(match device.connection {
            Connection::Usb => device.name.as_deref(),
            Connection::Wifi => None,
        });
        let family = kind.and_then(Family::of);
        let os = family.and_then(|family| match &device.os_version {
            Some(version) => family.os_at(version),
            None => family.os(),
        });
        Found {
            device,
            model,
            family,
            os,
        }
    }
}
