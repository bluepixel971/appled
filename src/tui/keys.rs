//! What each key does.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{
    app::{App, FILTERS, Next, Outside, TABS, Tab},
    list::List,
};
use crate::{platform, software::Product};

impl App {
    pub(super) fn key(&mut self, key: KeyEvent) -> Next {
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
            Tab::Install => &mut self.install,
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
            Tab::Install => self.load_itunes(),
        }
        self.log("reloading".into());
    }
}
