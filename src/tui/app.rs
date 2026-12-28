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
    mouse::Places,
    rows::{SYSTEMS, release_columns, version_key},
    sign_in::{Answer, Form},
};
use crate::{
    catalog::BUILD_HEADER,
    cli::icloud,
    devices,
    devices::Event,
    filter::Kind,
    notify::{self, News, summary},
    output::printable,
    settings::Settings,
    software::{
        Product,
        remove::{Program, Removable},
    },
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
    Software,
}

pub(super) const TABS: [(Tab, &str); 6] = [
    (Tab::Scan, "SCAN"),
    (Tab::Icloud, "ICLOUD"),
    (Tab::Updates, "UPDATES"),
    (Tab::Releases, "RELEASES"),
    (Tab::Jailbreak, "JAILBREAK"),
    (Tab::Software, "SOFTWARE"),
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
    Scan(Vec<devices::Found>, Vec<Event>),
    Icloud(std::result::Result<Vec<(u32, RemoteDevice)>, String>),
    Catalog(std::result::Result<Vec<Device>, String>),
    Firmwares(Device, std::result::Result<Vec<Group>, String>),
    Releases(std::result::Result<Vec<(String, Release)>, String>),
    Itunes(std::result::Result<Vec<Vec<String>>, String>),
    SignIn(Answer),
    Installed(std::result::Result<Vec<Program>, String>),
    /// A version of appled that was installed in the background
    Updated(String),
    Log(String),
    Nothing,
}

/// Something that needs the normal terminal
pub(super) enum Outside {
    Install(Product, Option<String>),
    Remove(Removable),
}

pub(super) enum Confirm {
    Sound(u32, Box<RemoteDevice>),
    SignOut(u32),
}

pub(super) enum Next {
    Stay,
    Quit,
    Leave(Outside),
}

/// A message that shows for a moment
pub(super) struct Toast {
    pub(super) since: Instant,
    pub(super) title: String,
    pub(super) body: String,
}

pub(super) struct App {
    pub(super) settings: Settings,
    pub(super) toasts: Vec<Toast>,
    news: News,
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
    /// What waits for a yes
    pub(super) confirm: Option<Confirm>,
    pub(super) sign_in: Option<Form>,
    pub(super) places: Places,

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

    pub(super) software: List,
    /// The first rows of `software`
    pub(super) installed: Vec<Program>,
    pub(super) itunes: Vec<Vec<String>>,
}

impl App {
    pub(super) fn new(sender: Sender<Message>, settings: Settings) -> Self {
        let mut app = Self {
            settings,
            toasts: Vec::new(),
            news: News::default(),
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
            confirm: None,
            sign_in: None,
            places: Places::default(),
            catalog: Vec::new(),
            models: List::new(
                &["NAME", "JAILBREAK", "ON VERSIONS", "IDENTIFIER"],
                "loading the device catalog...",
            ),
            search: String::new(),
            searching: false,
            device: None,
            firmwares: List::new(&BUILD_HEADER, ""),
            releases: List::new(
                &["SYSTEM", "VERSION", "BUILD", "TYPE", "FILES"],
                "loading releases...",
            ),
            all_releases: Vec::new(),
            jailbreak: List::new(&["JAILBREAK", "VERSIONS", "TYPE", "WORKS ON"], ""),
            jailbreak_tools: Vec::new(),
            software: List::new(&["SOFTWARE", "VERSION", "RELEASED", "ABOUT"], ""),
            installed: Vec::new(),
            itunes: Vec::new(),
        };
        app.show_software();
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

    /// Shows a message in the corner and, if wanted, on the desktop.
    pub(super) fn tell(&mut self, title: &str, body: &str) {
        self.toasts.push(Toast {
            since: Instant::now(),
            title: title.to_owned(),
            body: printable(body),
        });
        if self.settings.notifications {
            let (title, body) = (title.to_owned(), body.to_owned());
            self.spawn(move |_| match notify::show(&title, &body) {
                Ok(()) => Message::Nothing,
                Err(err) => Message::Log(format!("error: {err}")),
            });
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
                for event in log {
                    self.log(event.to_string());
                    match event {
                        Event::Connected(device) => self.tell("Connected", &device),
                        Event::Disconnected(device) => self.tell("Disconnected", &device),
                        Event::Warning(_) => {}
                    }
                }
            }
            Message::Icloud(Ok(devices)) => {
                self.icloud.note = "no devices".into();
                self.icloud_devices = devices;
                self.show_icloud();
            }
            Message::Icloud(Err(err)) => {
                self.icloud.note = format!("{err}\n\npress [a] to sign in to your Apple Account");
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
            Message::Firmwares(..) | Message::Nothing => {}
            Message::Releases(Ok(releases)) => {
                self.releases.note = "ipsw.me lists no such releases".into();
                self.all_releases = releases;
                let new = self
                    .news
                    .update(self.all_releases.iter().map(|(_, release)| release));
                if !new.is_empty() {
                    let new = summary(&new);
                    self.log(format!("+ released      {new}"));
                    self.tell("New from Apple", &new);
                }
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
            Message::Itunes(Ok(rows)) => {
                self.itunes = rows;
                self.show_software();
            }
            Message::Itunes(Err(err)) => self.log(format!("error: {err}")),
            Message::SignIn(answer) => self.sign_in_answer(answer),
            Message::Installed(Ok(programs)) => {
                self.installed = programs;
                self.show_software();
            }
            Message::Installed(Err(err)) => self.log(format!("error: {err}")),
            Message::Updated(version) => {
                self.log(format!(
                    "appled {version} installed; restart appled to use it"
                ));
                self.tell("appled is updated", &format!("Restart it to use {version}"));
            }
            Message::Log(line) => self.log(line),
        }
    }
}
