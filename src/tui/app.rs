//! The state of the interface, and how results from the background change it.

use std::{
    cmp::Reverse,
    collections::VecDeque,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

use appled::{
    detect::Connection,
    icloud::RemoteDevice,
    ipsw::{Device, Release},
    jailbreak::Tool,
};

use super::{
    list::{Group, List},
    rows::{SYSTEMS, release_columns, version_key},
};
use crate::{
    catalog::BUILD_HEADER, cli::icloud, devices, filter::Kind, output::printable, software::Product,
};

pub(super) const INTRO: Duration = Duration::from_millis(1500);
pub(super) const LOG_LINES: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Scan,
    Icloud,
    Updates,
    Releases,
    Jailbreak,
    Install,
}

pub(super) const TABS: [(Tab, &str); 6] = [
    (Tab::Scan, "SCAN"),
    (Tab::Icloud, "ICLOUD"),
    (Tab::Updates, "UPDATES"),
    (Tab::Releases, "RELEASES"),
    (Tab::Jailbreak, "JAILBREAK"),
    (Tab::Install, "INSTALL"),
];

/// The categories at the left
pub(super) const FILTERS: [(&str, Option<Kind>); 9] = [
    ("All", None),
    ("iPhone", Some(Kind::IPhone)),
    ("iPad", Some(Kind::IPad)),
    ("Mac", Some(Kind::Mac)),
    ("Apple TV", Some(Kind::AppleTv)),
    ("HomePod", Some(Kind::HomePod)),
    ("Watch", Some(Kind::Watch)),
    ("Vision Pro", Some(Kind::Vision)),
    ("iPod", Some(Kind::IPod)),
];

/// Results from the threads
pub(super) enum Message {
    Scan(Vec<devices::Found>, Vec<String>),
    Icloud(std::result::Result<Vec<(u32, RemoteDevice)>, String>),
    Catalog(std::result::Result<Vec<Device>, String>),
    Firmwares(Device, std::result::Result<Vec<Group>, String>),
    Releases(std::result::Result<Vec<(String, Release)>, String>),
    Itunes(std::result::Result<Vec<Vec<String>>, String>),
    Log(String),
}

/// Something that needs the normal terminal
pub(super) enum Outside {
    Login,
    Install(Product, Option<String>),
}

pub(super) enum Next {
    Stay,
    Quit,
    Leave(Outside),
}

pub(super) struct App {
    pub(super) start: Instant,
    pub(super) tab: Tab,
    pub(super) sender: Sender<Message>,
    pub(super) log: VecDeque<(Duration, String)>,
    /// Index in `FILTERS`
    pub(super) filter: usize,

    pub(super) scan: List,
    /// All devices; the lists only show what passes the filter
    pub(super) found: Vec<devices::Found>,

    pub(super) icloud: List,
    pub(super) icloud_devices: Vec<(u32, RemoteDevice)>,
    /// The device a sound was requested for, until confirmed
    pub(super) confirm_sound: Option<(u32, RemoteDevice)>,

    pub(super) catalog: Vec<Device>,
    pub(super) models: List,
    pub(super) search: String,
    pub(super) searching: bool,
    /// The device whose updates are shown instead of the models
    pub(super) device: Option<Device>,
    pub(super) firmwares: List,

    pub(super) releases: List,
    pub(super) all_releases: Vec<(String, Release)>,

    pub(super) jailbreak: List,
    /// What Enter opens for each row of `jailbreak`
    pub(super) jailbreak_tools: Vec<Option<&'static Tool>>,

    pub(super) install: List,
}

impl App {
    pub(super) fn new(sender: Sender<Message>) -> Self {
        let mut app = Self {
            start: Instant::now(),
            tab: Tab::Scan,
            sender,
            log: VecDeque::new(),
            filter: 0,
            scan: List::new(
                &devices::HEADER[1..],
                "Listening on USB and Wi-Fi...\nPlug in a device and unlock it.",
            ),
            found: Vec::new(),
            icloud: List::new(&icloud::HEADER, ""),
            icloud_devices: Vec::new(),
            confirm_sound: None,
            catalog: Vec::new(),
            models: List::new(&["NAME", "IDENTIFIER"], "loading the device catalog..."),
            search: String::new(),
            searching: false,
            device: None,
            firmwares: List::new(&BUILD_HEADER, ""),
            releases: List::new(
                &["SYSTEM", "VERSION", "BUILD", "TYPE", "FILES"],
                "loading releases...",
            ),
            all_releases: Vec::new(),
            jailbreak: List::new(&["DEVICE", "VERSION", "TOOL", "GOOD TO KNOW"], ""),
            jailbreak_tools: Vec::new(),
            install: List::new(&["SOFTWARE", "VERSION", "RELEASED", "ABOUT"], ""),
        };
        app.set_install(Vec::new());
        app.show_jailbreak();
        app.log("system online".into());
        app
    }

    pub(super) fn log(&mut self, line: String) {
        self.log.push_back((self.start.elapsed(), printable(&line)));
        if self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
    }

    pub(super) fn receive(&mut self, message: Message) {
        match message {
            Message::Scan(found, log) => {
                self.found = found;
                self.found
                    .sort_by_key(|found| found.device.connection != Connection::Usb);
                self.show_jailbreak();
                self.show_found();
                for line in log {
                    self.log(line);
                }
            }
            Message::Icloud(Ok(devices)) => {
                self.icloud.note = "no devices".into();
                self.icloud_devices = devices;
                self.show_icloud();
            }
            Message::Icloud(Err(err)) => {
                self.icloud.note = format!("{err}\n\npress [a] to add an Apple Account");
                self.icloud.set(Vec::new());
                self.icloud_devices.clear();
            }
            Message::Catalog(Ok(devices)) => {
                self.log(format!("catalog: {} device models", devices.len()));
                self.catalog = devices;
                self.filter_models();
            }
            Message::Catalog(Err(err)) => self.models.note = err,
            // Another device may have been chosen in the meantime.
            Message::Firmwares(device, result) if self.device.as_ref() == Some(&device) => {
                match result {
                    Ok(groups) => {
                        self.firmwares.note = "no updates".into();
                        self.firmwares.set(groups);
                    }
                    Err(err) => self.firmwares.note = err,
                }
            }
            Message::Firmwares(..) => {}
            Message::Releases(Ok(releases)) => {
                self.releases.note = "ipsw.me lists no such releases".into();
                self.all_releases = releases;
                self.all_releases.sort_by_cached_key(|(date, release)| {
                    let [system, version, _, kind, _] = release_columns(release);
                    let place = SYSTEMS.iter().position(|name| system.starts_with(name));
                    let place = place.unwrap_or(SYSTEMS.len());
                    let version = version_key(&version);
                    (
                        Reverse(date.clone()),
                        kind == "OTA",
                        place,
                        Reverse(version),
                    )
                });
                self.show_releases();
            }
            Message::Releases(Err(err)) => self.releases.note = err,
            Message::Itunes(Ok(rows)) => self.set_install(rows),
            Message::Itunes(Err(err)) => self.log(format!("error: {err}")),
            Message::Log(line) => self.log(line),
        }
    }
}
