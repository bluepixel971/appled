//! What each key does.

use appled::icloud::RemoteDevice;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{
    app::{App, Confirm, FILTERS, Next, Outside, TABS, Tab},
    list::List,
};
use crate::{cli::auth, platform, settings::Settings, software::Product};

impl App {
    pub(super) fn key(&mut self, key: KeyEvent) -> Next {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Next::Quit;
        }
        if self.sign_in.is_some() {
            self.sign_in_key(key);
            return Next::Stay;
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
        if let Some(confirm) = self.confirm.take() {
            if key.code != KeyCode::Char('y') {
                self.log("cancelled".into());
                return Next::Stay;
            }
            match confirm {
                Confirm::Sound(profile, device) => self.play_sound(profile, *device),
                Confirm::SignOut(profile) => self.sign_out(profile),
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
            KeyCode::Right | KeyCode::Char('f') => self.set_filter(self.filter + 1),
            KeyCode::Left | KeyCode::Char('F') => self.set_filter(self.filter + FILTERS.len() - 1),
            KeyCode::Char('a') if self.tab == Tab::Icloud => self.open_sign_in(""),
            KeyCode::Char('c') if self.tab == Tab::Icloud => {
                self.open_page(auth::REGISTER_PAGE);
                self.open_sign_in("create the account in your browser, then sign in here");
            }
            KeyCode::Char('s') if self.tab == Tab::Icloud => {
                self.confirm = self
                    .selected_icloud()
                    .map(|(profile, device)| Confirm::Sound(profile, Box::new(device)));
            }
            KeyCode::Char('x') if self.tab == Tab::Icloud => {
                self.confirm = self
                    .selected_icloud()
                    .map(|(profile, _)| Confirm::SignOut(profile));
            }
            KeyCode::Char('x') if self.tab == Tab::Software => {
                let selected = self.software.state.selected();
                if let Some(program) = selected.and_then(|index| self.installed.get(index)) {
                    return Next::Leave(Outside::Remove(program.product));
                }
                self.log("only installed software can be removed".into());
            }
            KeyCode::Char('n') => self.toggle_notifications(),
            KeyCode::Enter => return self.enter(),
            _ => {}
        }
        Next::Stay
    }

    fn open_page(&mut self, page: &str) {
        self.log(match platform::open_url(page) {
            Ok(()) => format!("opening {page}"),
            Err(_) => format!("open this in your browser: {page}"),
        });
    }

    fn selected_icloud(&self) -> Option<(u32, RemoteDevice)> {
        let selected = self.icloud.state.selected()?;
        self.shown_icloud().nth(selected).cloned()
    }

    fn toggle_notifications(&mut self) {
        // Another appled may have changed something in the meantime.
        let mut settings = Settings::load();
        settings.notifications = !self.settings.notifications;
        if let Err(err) = settings.save() {
            self.log(format!("error: {err}"));
        }
        self.settings = settings;
        let state = if self.settings.notifications {
            "on"
        } else {
            "off"
        };
        self.tell("Desktop notifications", state);
    }

    pub(super) fn enter(&mut self) -> Next {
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
                let identifier = &self.models.rows[index][3];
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
                    self.open_page(&tool.site);
                }
            }
            Tab::Software => {
                let Some(index) = index.checked_sub(self.installed.len()) else {
                    self.log("this is installed; press x to remove it".into());
                    return Next::Stay;
                };
                let (product, version) = match index {
                    0 => (Product::Driver, None),
                    1 => (Product::AppleDevices, None),
                    2 => (Product::Icloud, None),
                    3 => (Product::Itunes, None),
                    _ => (Product::Itunes, Some(self.itunes[index - 4][1].clone())),
                };
                return Next::Leave(Outside::Install(product, version));
            }
            Tab::Icloud | Tab::Updates | Tab::Releases => {}
        }
        Next::Stay
    }

    pub(super) fn turn(&mut self, by: usize) {
        let now = TABS.iter().position(|(tab, _)| *tab == self.tab);
        self.tab = TABS[(now.unwrap_or(0) + by) % TABS.len()].0;
    }

    pub(super) fn list(&mut self) -> &mut List {
        match self.tab {
            Tab::Scan => &mut self.scan,
            Tab::Icloud => &mut self.icloud,
            Tab::Updates if self.device.is_some() => &mut self.firmwares,
            Tab::Updates => &mut self.models,
            Tab::Releases => &mut self.releases,
            Tab::Jailbreak => &mut self.jailbreak,
            Tab::Software => &mut self.software,
        }
    }

    pub(super) fn reload(&mut self) {
        match self.tab {
            // Always live
            Tab::Scan | Tab::Jailbreak => return,
            Tab::Icloud => self.load_icloud(),
            Tab::Updates => match self.device.clone() {
                Some(device) => self.load_firmwares(device),
                None => self.load_catalog(),
            },
            Tab::Releases => self.load_releases(),
            Tab::Software => {
                self.load_itunes();
                self.load_installed();
            }
        }
        self.log("reloading".into());
    }
}
