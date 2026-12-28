//! The full-screen interface. Slow work runs in threads that report back over a
//! channel, so the screen always reacts to keys.

use std::{
    cmp::Reverse,
    collections::VecDeque,
    io,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

use appled::{
    detect::Connection,
    family::Family,
    icloud::RemoteDevice,
    ipsw::{Client, Device, Firmware, FirmwareKind, Release},
    jailbreak::{self, Chips, Tool},
};
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Cell, Paragraph, Row, Table, TableState},
};

use super::{
    BUILD_HEADER, Build, Result, auth,
    filter::{Filter, Kind},
    group_by_build, icloud, install, printable, scan,
};
use crate::platform;
use install::Product;

const FRAME: Duration = Duration::from_millis(80);
const INTRO: Duration = Duration::from_millis(1500);
const LOG_LINES: usize = 200;

const GREEN: Color = Color::Rgb(0, 255, 102);
const DIM: Color = Color::Rgb(0, 120, 56);
const RED: Color = Color::Rgb(255, 72, 88);
const AMBER: Color = Color::Rgb(255, 190, 60);
const TEXT: Color = Color::Rgb(186, 232, 204);
const BACK: Color = Color::Rgb(3, 10, 6);
const SELECTED: Color = Color::Rgb(0, 60, 28);

const SIDEBAR: u16 = 20;

const BANNER: [&str; 5] = [
    r"    _   ___ ___ _    ___ ___  ",
    r"   /_\ | _ \ _ \ |  | __|   \ ",
    r"  / _ \|  _/  _/ |__| _|| |) |",
    r" /_/ \_\_| |_| |____|___|___/ ",
    r"",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Scan,
    Icloud,
    Updates,
    Releases,
    Jailbreak,
    Install,
}

const TABS: [(Tab, &str); 6] = [
    (Tab::Scan, "SCAN"),
    (Tab::Icloud, "ICLOUD"),
    (Tab::Updates, "UPDATES"),
    (Tab::Releases, "RELEASES"),
    (Tab::Jailbreak, "JAILBREAK"),
    (Tab::Install, "INSTALL"),
];

/// The categories at the left
const FILTERS: [(&str, Option<Kind>); 9] = [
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
enum Message {
    Scan(Vec<scan::Found>, Vec<String>),
    Icloud(std::result::Result<Vec<(u32, RemoteDevice)>, String>),
    Catalog(std::result::Result<Vec<Device>, String>),
    Firmwares(Device, std::result::Result<Vec<Group>, String>),
    Releases(std::result::Result<Vec<(String, Release)>, String>),
    Itunes(std::result::Result<Vec<Vec<String>>, String>),
    Log(String),
}

/// Rows under a heading
type Group = (String, Vec<Vec<String>>);

/// A table that can be scrolled, and what to say while it is empty
struct List {
    header: Vec<&'static str>,
    rows: Vec<Vec<String>>,
    /// The headings, each with the index of the first row below it
    headings: Vec<(usize, String)>,
    /// Counts only `rows`, not the headings
    state: TableState,
    note: String,
}

impl List {
    fn new(header: &[&'static str], note: &str) -> Self {
        Self {
            header: header.to_vec(),
            rows: Vec::new(),
            headings: Vec::new(),
            state: TableState::default(),
            note: note.to_owned(),
        }
    }

    fn set(&mut self, groups: Vec<Group>) {
        self.rows.clear();
        self.headings.clear();
        for (heading, rows) in groups {
            if rows.is_empty() {
                continue;
            }
            self.headings.push((self.rows.len(), heading));
            // Names come from devices and networks.
            self.rows.extend(
                rows.iter()
                    .map(|row| row.iter().map(|cell| printable(cell)).collect()),
            );
        }
        let last = self.rows.len().checked_sub(1);
        self.state
            .select(last.map(|last| self.state.selected().unwrap_or(0).min(last)));
    }

    fn step(&mut self, by: isize) {
        if let Some(last) = self.rows.len().checked_sub(1) {
            let now = self.state.selected().unwrap_or(0);
            self.state
                .select(Some(now.saturating_add_signed(by).min(last)));
        }
    }
}

/// Something that needs the normal terminal
enum Outside {
    Login,
    Install(Product, Option<String>),
}

struct App {
    start: Instant,
    tab: Tab,
    sender: Sender<Message>,
    log: VecDeque<(Duration, String)>,
    /// Index in `FILTERS`
    filter: usize,

    scan: List,
    /// All devices; the lists only show what passes the filter
    found: Vec<scan::Found>,

    icloud: List,
    icloud_devices: Vec<(u32, RemoteDevice)>,
    /// The device a sound was requested for, until confirmed
    confirm_sound: Option<(u32, RemoteDevice)>,

    catalog: Vec<Device>,
    models: List,
    search: String,
    searching: bool,
    /// The device whose updates are shown instead of the models
    device: Option<Device>,
    firmwares: List,

    releases: List,
    all_releases: Vec<(String, Release)>,

    jailbreak: List,
    /// What Enter opens for each row of `jailbreak`
    jailbreak_tools: Vec<Option<&'static Tool>>,

    install: List,
}

pub fn run() -> Result<()> {
    let (sender, receiver) = mpsc::channel();
    let mut app = App::new(sender);
    app.watch_devices();
    app.load_icloud();
    app.load_catalog();
    app.load_releases();
    app.load_itunes();

    let mut terminal = ratatui::init();
    let result = app.main_loop(&mut terminal, &receiver);
    ratatui::restore();
    result
}

impl App {
    fn new(sender: Sender<Message>) -> Self {
        let mut app = Self {
            start: Instant::now(),
            tab: Tab::Scan,
            sender,
            log: VecDeque::new(),
            filter: 0,
            scan: List::new(
                &scan::HEADER[1..],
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

    fn main_loop(
        &mut self,
        terminal: &mut DefaultTerminal,
        receiver: &Receiver<Message>,
    ) -> Result<()> {
        loop {
            while let Ok(message) = receiver.try_recv() {
                self.receive(message);
            }
            terminal.draw(|frame| self.draw(frame))?;
            if !event::poll(FRAME)? {
                continue;
            }
            // Windows also reports when a key is let go.
            let Event::Key(key) = event::read()? else {
                continue;
            };
            if key.kind == KeyEventKind::Release {
                continue;
            }
            if self.start.elapsed() < INTRO {
                self.start -= INTRO;
                continue;
            }
            match self.key(key) {
                Next::Stay => {}
                Next::Quit => return Ok(()),
                Next::Leave(outside) => {
                    ratatui::restore();
                    let result = match outside {
                        Outside::Login => icloud::profiles().and_then(|profiles| {
                            auth::run(auth::Command::Login, &profiles, &[], false)
                        }),
                        Outside::Install(product, version) => install::run(
                            &Client::new(),
                            install::Options::new(product, version),
                            false,
                        ),
                    };
                    match &result {
                        Ok(()) => self.log("done".into()),
                        Err(err) => {
                            eprintln!("error: {err}");
                            self.log(format!("error: {err}"));
                        }
                    }
                    println!("\nPress Enter to return to appled.");
                    io::stdin().read_line(&mut String::new())?;
                    *terminal = ratatui::init();
                    self.load_icloud();
                }
            }
        }
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Next::Quit;
        }
        if self.searching {
            match key.code {
                KeyCode::Char(c) => self.search.push(c),
                KeyCode::Backspace => {
                    self.search.pop();
                }
                KeyCode::Esc => {
                    self.search.clear();
                    self.searching = false;
                }
                KeyCode::Enter | KeyCode::Down | KeyCode::Up | KeyCode::Tab => {
                    self.searching = false;
                }
                _ => {}
            }
            self.filter_models();
            return Next::Stay;
        }
        if let Some((profile, device)) = self.confirm_sound.take() {
            if key.code == KeyCode::Char('y') {
                self.play_sound(profile, device);
            } else {
                self.log("sound cancelled".into());
            }
            return Next::Stay;
        }

        match key.code {
            KeyCode::Char('q') => return Next::Quit,
            KeyCode::Char(digit @ '1'..='6') => {
                self.tab = TABS[digit as usize - '1' as usize].0;
            }
            KeyCode::Tab => self.turn(1),
            KeyCode::BackTab => self.turn(TABS.len() - 1),
            KeyCode::Down | KeyCode::Char('j') => self.list().step(1),
            KeyCode::Up | KeyCode::Char('k') => self.list().step(-1),
            KeyCode::PageDown => self.list().step(10),
            KeyCode::PageUp => self.list().step(-10),
            KeyCode::Home => self.list().step(isize::MIN),
            KeyCode::End => self.list().step(isize::MAX),
            KeyCode::Esc => self.device = None,
            KeyCode::Char('/') if self.tab == Tab::Updates => {
                self.device = None;
                self.searching = true;
            }
            KeyCode::Char('r') => self.reload(),
            KeyCode::Right | KeyCode::Char('f') => self.change_filter(1),
            KeyCode::Left | KeyCode::Char('F') => self.change_filter(FILTERS.len() - 1),
            KeyCode::Char('a') if self.tab == Tab::Icloud => return Next::Leave(Outside::Login),
            KeyCode::Char('s') if self.tab == Tab::Icloud => {
                self.confirm_sound = self
                    .icloud
                    .state
                    .selected()
                    .and_then(|index| self.shown_icloud().nth(index))
                    .cloned();
            }
            KeyCode::Enter => return self.enter(),
            _ => {}
        }
        Next::Stay
    }

    fn enter(&mut self) -> Next {
        let Some(index) = self.list().state.selected() else {
            return Next::Stay;
        };
        match self.tab {
            Tab::Scan => {
                let identifier = self
                    .shown_found()
                    .nth(index)
                    .and_then(|found| found.device.identifier.clone());
                match self
                    .catalog
                    .iter()
                    .find(|device| Some(&device.identifier) == identifier.as_ref())
                    .cloned()
                {
                    Some(device) => {
                        self.tab = Tab::Updates;
                        self.load_firmwares(device);
                    }
                    None => self.log("ipsw.me does not list this device".into()),
                }
            }
            Tab::Updates if self.device.is_none() => {
                let identifier = &self.models.rows[index][1];
                let device = self
                    .catalog
                    .iter()
                    .find(|device| device.identifier == *identifier)
                    .cloned();
                if let Some(device) = device {
                    self.load_firmwares(device);
                }
            }
            Tab::Jailbreak => {
                if let Some(tool) = self.jailbreak_tools[index] {
                    self.log(match platform::open_url(tool.site) {
                        Ok(()) => format!("opening {}", tool.site),
                        Err(_) => format!("open this in your browser: {}", tool.site),
                    });
                }
            }
            Tab::Install => {
                let (product, version) = match index {
                    0 => (Product::Driver, None),
                    1 => (Product::AppleDevices, None),
                    2 => (Product::Icloud, None),
                    3 => (Product::Itunes, None),
                    _ => (Product::Itunes, Some(self.install.rows[index][1].clone())),
                };
                return Next::Leave(Outside::Install(product, version));
            }
            Tab::Icloud | Tab::Updates | Tab::Releases => {}
        }
        Next::Stay
    }

    fn filter(&self) -> Filter {
        Filter {
            only: FILTERS[self.filter].1.into_iter().collect(),
        }
    }

    /// Whether the open tab shows the categories
    fn has_categories(&self) -> bool {
        match self.tab {
            Tab::Scan | Tab::Icloud | Tab::Releases => true,
            Tab::Updates => self.device.is_none(),
            Tab::Jailbreak | Tab::Install => false,
        }
    }

    /// How much a category has on the open tab
    fn count(&self, filter: &Filter) -> usize {
        match self.tab {
            Tab::Scan => self.found.iter().filter(|f| f.passes(filter)).count(),
            Tab::Icloud => self
                .icloud_devices
                .iter()
                .filter(|(_, device)| filter.allows_identifier(device.identifier.as_deref()))
                .count(),
            Tab::Releases => self
                .all_releases
                .iter()
                .filter(|(_, release)| filter.allows_systems(&release.systems))
                .count(),
            _ => self
                .catalog
                .iter()
                .filter(|device| {
                    filter.allows_identifier(Some(&device.identifier))
                        && super::matches_search(device, &self.search)
                })
                .count(),
        }
    }

    fn change_filter(&mut self, by: usize) {
        if !self.has_categories() {
            return;
        }
        self.filter = (self.filter + by) % FILTERS.len();
        for list in [&mut self.models, &mut self.releases] {
            list.state = TableState::default();
        }
        self.show_found();
        self.show_icloud();
        self.filter_models();
        self.show_releases();
    }

    fn shown_found(&self) -> impl Iterator<Item = &scan::Found> {
        let filter = self.filter();
        self.found.iter().filter(move |found| found.passes(&filter))
    }

    fn show_found(&mut self) {
        let on = |connection| {
            self.shown_found()
                .filter(|found| found.device.connection == connection)
                .map(|found| found.row()[1..].to_vec())
                .collect()
        };
        let groups = vec![
            ("USB".into(), on(Connection::Usb)),
            ("Wi-Fi".into(), on(Connection::Wifi)),
        ];
        self.scan.set(groups);
    }

    fn shown_icloud(&self) -> impl Iterator<Item = &(u32, RemoteDevice)> {
        let filter = self.filter();
        self.icloud_devices
            .iter()
            .filter(move |(_, device)| filter.allows_identifier(device.identifier.as_deref()))
    }

    fn show_icloud(&mut self) {
        let groups = grouped(self.shown_icloud().map(|(profile, device)| {
            let heading = format!("Account {profile}");
            (heading, icloud::row(device).to_vec())
        }));
        self.icloud.set(groups);
    }

    fn show_releases(&mut self) {
        let filter = self.filter();
        let shown = self
            .all_releases
            .iter()
            .filter(|(_, release)| filter.allows_systems(&release.systems));
        let groups = grouped(shown.map(|(date, release)| (date.clone(), release_row(release))));
        self.releases.set(groups);
    }

    fn turn(&mut self, by: usize) {
        let now = TABS.iter().position(|(tab, _)| *tab == self.tab);
        self.tab = TABS[(now.unwrap_or(0) + by) % TABS.len()].0;
    }

    fn list(&mut self) -> &mut List {
        match self.tab {
            Tab::Scan => &mut self.scan,
            Tab::Icloud => &mut self.icloud,
            Tab::Updates if self.device.is_some() => &mut self.firmwares,
            Tab::Updates => &mut self.models,
            Tab::Releases => &mut self.releases,
            Tab::Jailbreak => &mut self.jailbreak,
            Tab::Install => &mut self.install,
        }
    }

    fn reload(&mut self) {
        match self.tab {
            // Always live
            Tab::Scan | Tab::Jailbreak => return,
            Tab::Icloud => self.load_icloud(),
            Tab::Updates => match self.device.clone() {
                Some(device) => self.load_firmwares(device),
                None => self.load_catalog(),
            },
            Tab::Releases => self.load_releases(),
            Tab::Install => self.load_itunes(),
        }
        self.log("reloading".into());
    }

    fn log(&mut self, line: String) {
        self.log.push_back((self.start.elapsed(), printable(&line)));
        if self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
    }

    fn receive(&mut self, message: Message) {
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

    fn filter_models(&mut self) {
        let filter = self.filter();
        let mut shown: Vec<&Device> = self
            .catalog
            .iter()
            .filter(|device| {
                filter.allows_identifier(Some(&device.identifier))
                    && super::matches_search(device, &self.search)
            })
            .collect();
        shown
            .sort_by_cached_key(|device| (line(device).0, Reverse(generation(&device.identifier))));
        let groups = grouped(shown.into_iter().map(|device| {
            let row = vec![device.name.clone(), device.identifier.clone()];
            (line(device).1.to_owned(), row)
        }));
        self.models.set(groups);
        if !self.catalog.is_empty() {
            self.models.note = "no match".into();
        }
    }

    fn show_jailbreak(&mut self) {
        let mut tools = Vec::new();
        let mut present = Vec::new();
        for found in &self.found {
            let Some(chips) = found.device.identifier.as_deref().and_then(Chips::of) else {
                continue;
            };
            let [_, name, model, os, ..] = found.row();
            let device = if model == "-" { name } else { model };
            let Some(version) = &found.device.os_version else {
                present.push(
                    [&device, "-", "unknown", "unlock it to read the version"]
                        .map(str::to_owned)
                        .to_vec(),
                );
                tools.push(None);
                continue;
            };
            let supported = chips.tools(version);
            if supported.is_empty() {
                present.push(
                    [&device, &os, "none", "not supported by these tools"]
                        .map(str::to_owned)
                        .to_vec(),
                );
                tools.push(None);
            }
            for tool in supported {
                present.push(
                    [&device, &os, tool.name, tool.about]
                        .map(str::to_owned)
                        .to_vec(),
                );
                tools.push(Some(tool));
            }
        }
        let table = jailbreak::SUPPORT.iter().map(|support| {
            tools.push(Some(support.tool));
            let version = match support.to {
                Some(to) => format!("{} to {to}", support.from),
                None => format!("{} and later", support.from),
            };
            let row = vec![
                support.chips.devices().to_owned(),
                version,
                support.tool.name.to_owned(),
                support.tool.about.to_owned(),
            ];
            (format!("Chip {}", support.chips.name()), row)
        });
        let mut groups = vec![("Your devices".to_owned(), present)];
        groups.extend(grouped(table));
        let newer = [Chips::Newer.devices(), "any", "none", "no tool exists yet"];
        groups.push((
            format!("Chip {}", Chips::Newer.name()),
            vec![newer.map(str::to_owned).to_vec()],
        ));
        tools.push(None);
        self.jailbreak_tools = tools;
        self.jailbreak.set(groups);
    }

    fn set_install(&mut self, versions: Vec<Vec<String>>) {
        let fixed = [
            [
                "Apple driver",
                "latest",
                "USB driver and device service only",
            ],
            [
                "Apple Devices",
                "store",
                "manage, back up and restore devices",
            ],
            ["iCloud", "store", "iCloud for Windows"],
            ["iTunes", "latest", "from apple.com"],
        ];
        let rows: Vec<Vec<String>> = fixed
            .iter()
            .map(|[name, version, about]| [name, version, "-", about].map(str::to_owned).to_vec())
            .collect();
        self.install.set(vec![
            ("Current".into(), rows),
            ("Older versions of iTunes".into(), versions),
        ]);
    }

    // Work in the background

    fn spawn(&self, work: impl FnOnce(&Client) -> Message + Send + 'static) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            // Fails only when the interface is already closed.
            let _ = sender.send(work(&Client::new()));
        });
    }

    fn watch_devices(&self) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            let client = Client::new();
            let mut watcher = scan::Watcher::new(&client, Filter::default());
            loop {
                let (found, log) = watcher.poll();
                if sender.send(Message::Scan(found, log)).is_err() {
                    return;
                }
                thread::sleep(scan::POLL_INTERVAL);
            }
        });
    }

    fn load_icloud(&mut self) {
        self.icloud.note = "contacting Apple...".into();
        self.spawn(|_| {
            let load = || -> Result<Vec<(u32, RemoteDevice)>> {
                let profiles = icloud::profiles()?;
                let mut all = Vec::new();
                for profile in icloud::choose(&profiles, &["all".to_owned()])? {
                    let devices = icloud::open(&profiles, &profile)?
                        .devices(false, false)
                        .map_err(|err| format!("{}: {err}", auth::describe(&profile)))?;
                    all.extend(devices.into_iter().map(|device| (profile.number, device)));
                }
                Ok(all)
            };
            Message::Icloud(load().map_err(|err| err.to_string()))
        });
    }

    fn play_sound(&mut self, profile: u32, device: RemoteDevice) {
        self.log(format!("asking {} to play a sound", icloud::label(&device)));
        self.spawn(move |_| {
            let play = || -> Result<()> {
                let profiles = icloud::profiles()?;
                let chosen = icloud::choose(&profiles, &[profile.to_string()])?;
                let mut find_my = icloud::open(&profiles, &chosen[0])?;
                // Find My wants a session that has listed the devices.
                find_my.devices(false, false)?;
                Ok(find_my.play_sound(&device)?)
            };
            Message::Log(match play() {
                Ok(()) => "sound requested".into(),
                Err(err) => format!("error: {err}"),
            })
        });
    }

    fn load_catalog(&self) {
        self.spawn(|client| Message::Catalog(client.devices().map_err(|err| err.to_string())));
    }

    fn load_firmwares(&mut self, device: Device) {
        self.firmwares.set(Vec::new());
        self.firmwares.state = TableState::default();
        self.firmwares.note = "loading updates...".into();
        self.device = Some(device.clone());
        self.spawn(move |client| {
            let load = |kind| client.firmwares(&device.identifier, kind);
            let groups = load(FirmwareKind::Ipsw)
                .and_then(|ipsw| {
                    // Apple Watch has no restore images.
                    if ipsw.firmwares.is_empty() {
                        load(FirmwareKind::Ota)
                    } else {
                        Ok(ipsw)
                    }
                })
                .map(|list| by_major_version(&device, &list.firmwares))
                .map_err(|err| err.to_string());
            Message::Firmwares(device, groups)
        });
    }

    fn load_releases(&self) {
        self.spawn(|client| {
            Message::Releases(
                client
                    .releases()
                    .map(|days| {
                        days.into_iter()
                            .flat_map(|day| {
                                let date = day.date;
                                day.releases
                                    .into_iter()
                                    .map(move |release| (date.clone(), release))
                            })
                            .collect()
                    })
                    .map_err(|err| err.to_string()),
            )
        });
    }

    fn load_itunes(&self) {
        self.spawn(|client| {
            Message::Itunes(
                client
                    .itunes()
                    .map(|versions| {
                        versions
                            .into_iter()
                            .map(|itunes| {
                                let released = itunes.released().unwrap_or("-").to_owned();
                                vec!["iTunes".into(), itunes.version, released, String::new()]
                            })
                            .collect()
                    })
                    .map_err(|err| err.to_string()),
            )
        });
    }

    // Drawing

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        frame.render_widget(Block::new().style(Style::new().bg(BACK).fg(TEXT)), area);
        let time = self.start.elapsed();
        if time < INTRO {
            draw_intro(frame, area, time);
            return;
        }

        // Small windows get the content instead of the decoration.
        let banner = if area.height >= 24 {
            BANNER.len() as u16
        } else {
            0
        };
        let log = if area.height >= 16 { 5 } else { 0 };
        let [top, tabs, content, bottom, help] = Layout::vertical([
            Constraint::Length(banner),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(log),
            Constraint::Length(1),
        ])
        .areas(area);

        let banner = Paragraph::new(BANNER.map(Line::from).to_vec());
        frame.render_widget(banner.style(Style::new().fg(GREEN)), top);
        self.draw_tabs(frame, tabs, time);
        if self.has_categories() && content.width >= 4 * SIDEBAR {
            let [left, right] =
                Layout::horizontal([Constraint::Length(SIDEBAR), Constraint::Min(0)])
                    .areas(content);
            self.draw_categories(frame, left);
            self.draw_list(frame, right);
        } else {
            self.draw_list(frame, content);
        }
        self.draw_log(frame, bottom);
        self.draw_help(frame, help);
    }

    fn draw_tabs(&self, frame: &mut Frame, area: Rect, time: Duration) {
        let mut spans = Vec::new();
        for (index, (tab, name)) in TABS.iter().enumerate() {
            let style = if *tab == self.tab {
                Style::new().bg(GREEN).fg(BACK).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(DIM)
            };
            spans.push(Span::styled(format!(" {}:{name} ", index + 1), style));
            spans.push(Span::raw(" "));
        }
        let blink = if time.as_millis() / 500 % 2 == 0 {
            "●"
        } else {
            " "
        };
        spans.push(Span::styled(
            format!(" {blink} LIVE {} device(s)", self.found.len()),
            Style::new().fg(AMBER),
        ));
        frame.render_widget(Line::from(spans), area);
    }

    fn draw_categories(&self, frame: &mut Frame, area: Rect) {
        let width = usize::from(area.width.saturating_sub(4));
        let lines: Vec<Line> = FILTERS
            .iter()
            .enumerate()
            .map(|(index, (name, kind))| {
                let count = self.count(&Filter {
                    only: kind.iter().copied().collect(),
                });
                let gap = width.saturating_sub(name.len());
                let style = if index == self.filter {
                    Style::new()
                        .bg(SELECTED)
                        .fg(GREEN)
                        .add_modifier(Modifier::BOLD)
                } else if count == 0 {
                    Style::new().fg(DIM)
                } else {
                    Style::new()
                };
                Line::styled(format!(" {name}{count:>gap$} "), style)
            })
            .collect();
        frame.render_widget(Paragraph::new(lines).block(panel("show")), area);
    }

    fn draw_list(&mut self, frame: &mut Frame, area: Rect) {
        let title = match (self.tab, &self.device) {
            (Tab::Scan, _) => "devices in range".to_owned(),
            (Tab::Icloud, _) => "find my".to_owned(),
            (Tab::Updates, Some(device)) => format!("{} / {}", device.name, device.identifier),
            (Tab::Updates, None) if !self.searching && self.search.is_empty() => {
                "choose a device".to_owned()
            }
            (Tab::Updates, None) => {
                let cursor = if self.searching { "_" } else { "" };
                format!("search: {}{cursor}", self.search)
            }
            (Tab::Releases, _) => "latest releases".to_owned(),
            (Tab::Jailbreak, _) => "jailbreak support, 28 december 2026".to_owned(),
            (Tab::Install, _) => "apple software for windows".to_owned(),
        };
        let title = if self.filter > 0 && self.has_categories() {
            format!("{title} / {}", FILTERS[self.filter].0)
        } else {
            title
        };
        let list = self.list();
        let block = panel(&title);
        if list.rows.is_empty() {
            let note = Paragraph::new(format!("\n  {}", list.note.replace('\n', "\n  ")));
            frame.render_widget(note.block(block), area);
            return;
        }
        let widths: Vec<Constraint> = (0..list.header.len())
            .map(|column| {
                let cells = list.rows.iter().map(|row| row[column].chars().count());
                let width = cells.max().unwrap_or(0).max(list.header[column].len());
                Constraint::Length(u16::try_from(width).unwrap_or(u16::MAX))
            })
            .collect();
        let columns = u16::try_from(list.header.len()).unwrap_or(1);
        let selected = list.state.selected().unwrap_or(0);
        let mut rows = Vec::new();
        // The table also counts the headings.
        let mut state = list.state;
        for (index, (start, heading)) in list.headings.iter().enumerate() {
            let end = list
                .headings
                .get(index + 1)
                .map_or(list.rows.len(), |next| next.0);
            let at = rows.len();
            let text = Line::from(vec![
                Span::styled(
                    heading.as_str(),
                    Style::new().fg(GREEN).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("  {}", end - start), Style::new().fg(DIM)),
            ]);
            let cell = Cell::from(text).column_span(columns);
            rows.push(Row::new([cell]).top_margin(u16::from(index > 0)));
            rows.extend(list.rows[*start..end].iter().map(|row| to_row(row)));
            if (*start..end).contains(&selected) {
                state.select(Some(at + 1 + selected - start));
                if selected == *start {
                    // Scrolling up to the first row also shows its heading.
                    *state.offset_mut() = state.offset().min(at);
                }
            }
        }
        let table = Table::new(rows, widths)
            .header(
                Row::new(list.header.clone())
                    .style(Style::new().fg(DIM).add_modifier(Modifier::BOLD)),
            )
            .column_spacing(2)
            .row_highlight_style(Style::new().bg(SELECTED))
            .highlight_symbol("> ")
            .block(block);
        frame.render_stateful_widget(table, area, &mut state);
        *list.state.offset_mut() = state.offset();
    }

    fn draw_log(&self, frame: &mut Frame, area: Rect) {
        let height = usize::from(area.height.saturating_sub(2));
        let skip = self.log.len().saturating_sub(height);
        let lines: Vec<Line> = self
            .log
            .iter()
            .skip(skip)
            .map(|(time, line)| {
                let color = match line.split(' ').next() {
                    Some("-" | "error:") => RED,
                    Some("warning:") => AMBER,
                    _ => GREEN,
                };
                Line::from(vec![
                    Span::styled(
                        format!("[{:>7.1}] ", time.as_secs_f32()),
                        Style::new().fg(DIM),
                    ),
                    Span::styled(line.as_str(), Style::new().fg(color)),
                ])
            })
            .collect();
        frame.render_widget(Paragraph::new(lines).block(panel("log")), area);
    }

    fn draw_help(&self, frame: &mut Frame, area: Rect) {
        if let Some((_, device)) = &self.confirm_sound {
            let question = format!(" play a sound on {}? [y/n]", icloud::label(device));
            frame.render_widget(Line::styled(question, Style::new().fg(AMBER)), area);
            return;
        }
        let keys = match self.tab {
            _ if self.searching => "type to search  [enter] done  [esc] clear",
            Tab::Scan => "[enter] show updates",
            Tab::Icloud => "[s] play sound  [a] add account  [r] reload",
            Tab::Updates if self.device.is_some() => "[esc] back  [r] reload",
            Tab::Updates => "[/] search  [enter] show updates",
            Tab::Releases => "[r] reload",
            Tab::Jailbreak => "[enter] open the tool's website",
            Tab::Install => "[enter] install",
        };
        let categories = if self.has_categories() {
            "  [←→] category"
        } else {
            ""
        };
        let text = format!(" {keys}{categories}  [↑↓] move  [1-6] tab  [q] quit");
        frame.render_widget(Line::styled(text, Style::new().fg(DIM)), area);
    }
}

enum Next {
    Stay,
    Quit,
    Leave(Outside),
}

/// The order of systems within a day
const SYSTEMS: [&str; 7] = [
    "iOS", "iPadOS", "macOS", "watchOS", "tvOS", "audioOS", "visionOS",
];

fn to_row(row: &[String]) -> Row<'_> {
    Row::new(row.iter().map(|cell| {
        Cell::from(cell.as_str()).style(match cell.as_str() {
            "no" | "none" | "offline" | "recovery" | "DFU" => Style::new().fg(RED),
            "-" => Style::new().fg(DIM),
            _ => Style::new(),
        })
    }))
}

/// Puts neighbours with the same heading together.
fn grouped(rows: impl Iterator<Item = (String, Vec<String>)>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (heading, row) in rows {
        match groups.last_mut() {
            Some((last, rows)) if *last == heading => rows.push(row),
            _ => groups.push((heading, vec![row])),
        }
    }
    groups
}

/// The product line of a device, with its place in the list
fn line(device: &Device) -> (usize, &'static str) {
    const LINES: [(Family, &str, &str); 22] = [
        (Family::IPhone, "", "iPhone"),
        (Family::IPad, "iPad Pro", "iPad Pro"),
        (Family::IPad, "iPad Air", "iPad Air"),
        (Family::IPad, "iPad mini", "iPad mini"),
        (Family::IPad, "", "iPad"),
        (Family::Mac, "MacBook Pro", "MacBook Pro"),
        (Family::Mac, "MacBook Air", "MacBook Air"),
        (Family::Mac, "MacBook", "MacBook"),
        (Family::Mac, "iMac", "iMac"),
        (Family::Mac, "Mac mini", "Mac mini"),
        (Family::Mac, "Mac Studio", "Mac Studio"),
        (Family::Mac, "Mac Pro", "Mac Pro"),
        (Family::Mac, "", "Other Macs"),
        (Family::Watch, "", "Apple Watch"),
        (Family::AppleTv, "", "Apple TV"),
        (Family::HomePod, "", "HomePod"),
        (Family::HomeView, "", "HomeView"),
        (Family::Vision, "", "Vision Pro"),
        (Family::IPod, "", "iPod touch"),
        (Family::AirPort, "", "AirPort"),
        (Family::Bridge, "", "T2 chip in Intel Macs"),
        // Never matches; keeps the rest at the end.
        (Family::Bridge, "\0", "Other"),
    ];
    let family = Family::of(&device.identifier);
    let place = LINES
        .iter()
        .position(|(of, start, _)| family == Some(*of) && device.name.starts_with(start))
        .unwrap_or(LINES.len() - 1);
    (place, LINES[place].2)
}

/// Orders the models of a line by age: `Mac16,1` is newer than `MacBookPro18,3`.
fn generation(identifier: &str) -> (bool, u32, Reverse<u32>) {
    let digits = identifier.find(|c: char| c.is_ascii_digit());
    let (name, number) = identifier.split_at(digits.unwrap_or(identifier.len()));
    let (major, minor) = number.split_once(',').unwrap_or((number, ""));
    let number = |text: &str| text.parse().unwrap_or(0);
    (name == "Mac", number(major), Reverse(number(minor)))
}

fn version_key(version: &str) -> Vec<u32> {
    version
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// System, version, build, type and number of files
fn release_columns(release: &Release) -> [String; 5] {
    let label = release.label();
    let (label, kind) = match label.strip_suffix(" OTA") {
        Some(label) => (label, "OTA"),
        None => (label.as_str(), "full"),
    };
    let build = release.build().unwrap_or("-");
    let name = label.split(" (").next().unwrap_or(label);
    let (system, version) = name.rsplit_once(' ').unwrap_or((name, "-"));
    [system, version, build, kind, &release.count.to_string()].map(str::to_owned)
}

fn release_row(release: &Release) -> Vec<String> {
    release_columns(release).to_vec()
}

fn by_major_version(device: &Device, firmwares: &[Firmware]) -> Vec<Group> {
    let family = Family::of(&device.identifier);
    grouped(group_by_build(firmwares).iter().map(|build| {
        let row = Build::row(build);
        let os = family.and_then(|family| family.os_at(&row[0]));
        let major = row[0].split(['.', ' ']).next().unwrap_or_default();
        let heading = match os {
            Some(os) => format!("{os} {major}"),
            None => format!("Version {major}"),
        };
        (heading, row.to_vec())
    }))
}

fn panel(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(DIM))
        .title(Span::styled(
            format!(" {title} "),
            Style::new().fg(GREEN).add_modifier(Modifier::BOLD),
        ))
}

/// Falling characters, with the banner on top
fn draw_intro(frame: &mut Frame, area: Rect, time: Duration) {
    const GLYPHS: &[u8] = b"0123456789ABCDEF<>/\\|=+*#$%&";
    let tick = usize::try_from(time.as_millis() / 60).unwrap_or(0);
    let height = usize::from(area.height).max(1);
    let buffer = frame.buffer_mut();
    for x in 0..usize::from(area.width) {
        // Scrambles the column number, so that neighbours look unrelated.
        let seed = x.wrapping_mul(2_654_435_761) >> 7;
        let head = (tick * (1 + seed % 3) + seed) % (height * 2);
        for trail in 0..8 {
            let Some(y) = head.checked_sub(trail).filter(|y| *y < height) else {
                continue;
            };
            let glyph = GLYPHS[(seed + y * 7 + tick) % GLYPHS.len()] as char;
            let color = match trail {
                0 => Color::Rgb(200, 255, 220),
                1..=3 => GREEN,
                _ => DIM,
            };
            if let Some(cell) = buffer.cell_mut((area.x + x as u16, area.y + y as u16)) {
                cell.set_char(glyph).set_fg(color);
            }
        }
    }
    let width = BANNER[0].len() as u16;
    let banner = area.centered(
        Constraint::Length(width),
        Constraint::Length(BANNER.len() as u16),
    );
    frame.render_widget(ratatui::widgets::Clear, banner);
    let style = Style::new().fg(GREEN).bg(BACK).add_modifier(Modifier::BOLD);
    frame.render_widget(
        Paragraph::new(BANNER.map(Line::from).to_vec()).style(style),
        banner,
    );
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn app() -> App {
        let mut app = App::new(mpsc::channel().0);
        app.start -= INTRO;
        app.receive(Message::Catalog(Ok(["iPhone14,2", "iPad13,1"]
            .map(|identifier| Device {
                name: format!("Model {identifier}"),
                identifier: identifier.into(),
                boards: Vec::new(),
            })
            .into())));
        app
    }

    fn press(app: &mut App, code: KeyCode) -> Next {
        app.key(KeyEvent::from(code))
    }

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn draws_every_tab_at_any_size() {
        let mut app = app();
        for (index, (_, name)) in TABS.iter().enumerate() {
            press(&mut app, KeyCode::Char((b'1' + index as u8) as char));
            assert!(screen(&mut app, 100, 30).contains(name));
            screen(&mut app, 20, 5);
            screen(&mut app, 1, 1);
        }
        app.start = Instant::now();
        screen(&mut app, 100, 30);
        screen(&mut app, 1, 1);
    }

    #[test]
    fn searches_models_including_letters_that_are_shortcuts() {
        let mut app = app();
        press(&mut app, KeyCode::Char('3'));
        press(&mut app, KeyCode::Char('/'));
        for c in "ipad13".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        assert_eq!(app.models.rows, [["Model iPad13,1", "iPad13,1"]]);
        press(&mut app, KeyCode::Char('q'));
        assert!(app.models.rows.is_empty());
    }

    #[test]
    fn filter_applies_to_the_models() {
        let mut app = app();
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(app.models.rows, [["Model iPhone14,2", "iPhone14,2"]]);
        assert!(screen(&mut app, 100, 30).contains("/ iPhone"));
        press(&mut app, KeyCode::Char('F'));
        assert_eq!(app.models.rows.len(), 2);
    }

    #[test]
    fn lists_are_grouped() {
        let mut app = app();
        press(&mut app, KeyCode::Char('3'));
        let headings: Vec<_> = app.models.headings.iter().map(|h| h.1.as_str()).collect();
        assert_eq!(headings, ["iPhone", "iPad"]);
        // Arrows change the category here, but not on a tab without categories.
        press(&mut app, KeyCode::Right);
        assert_eq!(app.filter, 1);
        press(&mut app, KeyCode::Char('5'));
        press(&mut app, KeyCode::Right);
        assert_eq!(app.filter, 1);
        assert!(screen(&mut app, 120, 40).contains("Dopamine"));
        assert_eq!(app.jailbreak.rows.len(), app.jailbreak_tools.len());
    }

    #[test]
    fn orders_models_by_age() {
        assert!(generation("Mac16,1") > generation("MacBookPro18,3"));
        assert!(generation("iPhone18,1") > generation("iPhone9,1"));
        assert!(generation("iPhone18,1") > generation("iPhone18,2"));
    }

    #[test]
    fn install_starts_what_is_selected() {
        let mut app = app();
        app.receive(Message::Itunes(Ok(vec![
            ["iTunes", "12.9", "2018-09-25", ""]
                .map(str::to_owned)
                .to_vec(),
        ])));
        press(&mut app, KeyCode::Char('6'));
        press(&mut app, KeyCode::End);
        let next = press(&mut app, KeyCode::Enter);
        assert!(matches!(
            next,
            Next::Leave(Outside::Install(Product::Itunes, Some(version))) if version == "12.9"
        ));
    }
}
