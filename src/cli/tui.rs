//! The full-screen interface. Slow work runs in threads that report back over a
//! channel, so the screen always reacts to keys.

use std::{
    collections::VecDeque,
    io,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

use appled::{
    icloud::RemoteDevice,
    ipsw::{Client, Device, Firmware, FirmwareKind, Release},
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
use install::Product;

const FRAME: Duration = Duration::from_millis(80);
const INTRO: Duration = Duration::from_millis(1500);
const LOG_LINES: usize = 200;

const GREEN: Color = Color::Rgb(0, 255, 102);
const DIM: Color = Color::Rgb(0, 120, 56);
const RED: Color = Color::Rgb(255, 72, 88);
const AMBER: Color = Color::Rgb(255, 190, 60);
const BACK: Color = Color::Rgb(3, 10, 6);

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
    Install,
}

const TABS: [(Tab, &str); 5] = [
    (Tab::Scan, "SCAN"),
    (Tab::Icloud, "ICLOUD"),
    (Tab::Updates, "UPDATES"),
    (Tab::Releases, "RELEASES"),
    (Tab::Install, "INSTALL"),
];

/// What the filter key goes through
const FILTERS: [(&str, Option<Kind>); 9] = [
    ("everything", None),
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
    Firmwares(Device, std::result::Result<Vec<[String; 6]>, String>),
    Releases(std::result::Result<Vec<(String, Release)>, String>),
    Itunes(std::result::Result<Vec<Vec<String>>, String>),
    Log(String),
}

/// A table that can be scrolled, and what to say while it is empty
struct List {
    header: Vec<&'static str>,
    rows: Vec<Vec<String>>,
    state: TableState,
    note: String,
}

impl List {
    fn new(header: &[&'static str], note: &str) -> Self {
        Self {
            header: header.to_vec(),
            rows: Vec::new(),
            state: TableState::default(),
            note: note.to_owned(),
        }
    }

    fn set(&mut self, rows: Vec<Vec<String>>) {
        // Names come from devices and networks.
        self.rows = rows
            .into_iter()
            .map(|row| row.iter().map(|cell| printable(cell)).collect())
            .collect();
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
            scan: List::new(&scan::HEADER, "listening on USB and Wi-Fi..."),
            found: Vec::new(),
            icloud: List::new(&["#", "NAME", "MODEL", "STATUS", "BATTERY", "LOCATION"], ""),
            icloud_devices: Vec::new(),
            confirm_sound: None,
            catalog: Vec::new(),
            models: List::new(&["NAME", "IDENTIFIER"], "loading the device catalog..."),
            search: String::new(),
            searching: false,
            device: None,
            firmwares: List::new(&BUILD_HEADER, ""),
            releases: List::new(&["DATE", "RELEASE", "FILES"], "loading releases..."),
            all_releases: Vec::new(),
            install: List::new(&["SOFTWARE", "VERSION", "RELEASED", "ABOUT"], ""),
        };
        app.set_install(Vec::new());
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
            KeyCode::Char(digit @ '1'..='5') => {
                self.tab = TABS[digit as usize - '1' as usize].0;
            }
            KeyCode::Tab | KeyCode::Right => self.turn(1),
            KeyCode::BackTab | KeyCode::Left => self.turn(TABS.len() - 1),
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
            KeyCode::Char('f') => self.change_filter(1),
            KeyCode::Char('F') => self.change_filter(FILTERS.len() - 1),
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

    fn change_filter(&mut self, by: usize) {
        self.filter = (self.filter + by) % FILTERS.len();
        self.device = None;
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
        let rows = self.shown_found().map(|found| found.row().into()).collect();
        self.scan.set(rows);
    }

    fn shown_icloud(&self) -> impl Iterator<Item = &(u32, RemoteDevice)> {
        let filter = self.filter();
        self.icloud_devices
            .iter()
            .filter(move |(_, device)| filter.allows_identifier(device.identifier.as_deref()))
    }

    fn show_icloud(&mut self) {
        let rows = self
            .shown_icloud()
            .map(|(profile, device)| {
                let mut row = vec![profile.to_string()];
                row.extend(icloud::row(device));
                row
            })
            .collect();
        self.icloud.set(rows);
    }

    fn show_releases(&mut self) {
        let filter = self.filter();
        let rows = self
            .all_releases
            .iter()
            .filter(|(_, release)| filter.allows_systems(&release.systems))
            .map(|(date, release)| vec![date.clone(), release.label(), release.count.to_string()])
            .collect();
        self.releases.set(rows);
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
            Tab::Install => &mut self.install,
        }
    }

    fn reload(&mut self) {
        match self.tab {
            // Always live
            Tab::Scan => return,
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
                    Ok(rows) => {
                        self.firmwares.note = "no updates".into();
                        self.firmwares
                            .set(rows.into_iter().map(Vec::from).collect());
                    }
                    Err(err) => self.firmwares.note = err,
                }
            }
            Message::Firmwares(..) => {}
            Message::Releases(Ok(releases)) => {
                self.releases.note = "ipsw.me lists no such releases".into();
                self.all_releases = releases;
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
        let rows = self
            .catalog
            .iter()
            .rev()
            .filter(|device| {
                filter.allows_identifier(Some(&device.identifier))
                    && super::matches_search(device, &self.search)
            })
            .map(|device| vec![device.name.clone(), device.identifier.clone()])
            .collect();
        self.models.set(rows);
        if !self.catalog.is_empty() {
            self.models.note = "no match".into();
        }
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
        let mut rows: Vec<Vec<String>> = fixed
            .iter()
            .map(|[name, version, about]| [name, version, "-", about].map(str::to_owned).to_vec())
            .collect();
        rows.extend(versions);
        self.install.set(rows);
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
            let rows = load(FirmwareKind::Ipsw)
                .and_then(|ipsw| {
                    // Apple Watch has no restore images.
                    if ipsw.firmwares.is_empty() {
                        load(FirmwareKind::Ota)
                    } else {
                        Ok(ipsw)
                    }
                })
                .map(|list| rows(&list.firmwares))
                .map_err(|err| err.to_string());
            Message::Firmwares(device, rows)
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
        frame.render_widget(Block::new().style(Style::new().bg(BACK).fg(GREEN)), area);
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
        let log = if area.height >= 16 { 6 } else { 0 };
        let [top, tabs, content, bottom, help] = Layout::vertical([
            Constraint::Length(banner),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(log),
            Constraint::Length(1),
        ])
        .areas(area);

        frame.render_widget(Paragraph::new(BANNER.map(Line::from).to_vec()), top);
        self.draw_tabs(frame, tabs, time);
        self.draw_list(frame, content);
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
        if self.filter > 0 {
            spans.push(Span::styled(
                format!("  only {}", FILTERS[self.filter].0),
                Style::new().fg(GREEN).add_modifier(Modifier::BOLD),
            ));
        }
        frame.render_widget(Line::from(spans), area);
    }

    fn draw_list(&mut self, frame: &mut Frame, area: Rect) {
        let title = match (self.tab, &self.device) {
            (Tab::Scan, _) => "devices in range".to_owned(),
            (Tab::Icloud, _) => "find my".to_owned(),
            (Tab::Updates, Some(device)) => format!("{} / {}", device.name, device.identifier),
            (Tab::Updates, None) => {
                let cursor = if self.searching { "_" } else { "" };
                format!("search: {}{cursor}", self.search)
            }
            (Tab::Releases, _) => "latest releases".to_owned(),
            (Tab::Install, _) => "apple software for windows".to_owned(),
        };
        let list = self.list();
        let block = panel(&format!("{title} [{}]", list.rows.len()));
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
        let rows = list.rows.iter().map(|row| {
            Row::new(row.iter().map(|cell| {
                Cell::from(cell.as_str()).style(match cell.as_str() {
                    "no" | "offline" | "recovery" | "DFU" => Style::new().fg(RED),
                    "-" => Style::new().fg(DIM),
                    _ => Style::new(),
                })
            }))
        });
        let table = Table::new(rows, widths)
            .header(
                Row::new(list.header.clone())
                    .style(Style::new().fg(DIM).add_modifier(Modifier::BOLD)),
            )
            .column_spacing(2)
            .row_highlight_style(Style::new().bg(Color::Rgb(0, 60, 28)))
            .highlight_symbol("> ")
            .block(block);
        frame.render_stateful_widget(table, area, &mut list.state);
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
            Tab::Install => "[enter] install",
        };
        let text = format!(" {keys}  [f] filter  [1-5] switch  [up/down] move  [q] quit");
        frame.render_widget(Line::styled(text, Style::new().fg(DIM)), area);
    }
}

enum Next {
    Stay,
    Quit,
    Leave(Outside),
}

fn rows(firmwares: &[Firmware]) -> Vec<[String; 6]> {
    group_by_build(firmwares).iter().map(Build::row).collect()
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
        assert!(screen(&mut app, 100, 30).contains("only iPhone"));
        press(&mut app, KeyCode::Char('F'));
        assert_eq!(app.models.rows.len(), 2);
    }

    #[test]
    fn install_starts_what_is_selected() {
        let mut app = app();
        app.receive(Message::Itunes(Ok(vec![
            ["iTunes", "12.9", "2018-09-25", ""]
                .map(str::to_owned)
                .to_vec(),
        ])));
        press(&mut app, KeyCode::Char('5'));
        press(&mut app, KeyCode::End);
        let next = press(&mut app, KeyCode::Enter);
        assert!(matches!(
            next,
            Next::Leave(Outside::Install(Product::Itunes, Some(version))) if version == "12.9"
        ));
    }
}
