//! Fills the lists from what is known, within the chosen category.

use std::cmp::Reverse;

use appled::{
    detect::Connection,
    icloud::RemoteDevice,
    ipsw::Device,
    jailbreak::{self, Chips},
};
use ratatui::widgets::TableState;

use super::{
    app::{App, FILTERS, Tab},
    list::grouped,
    rows::{generation, line, release_row},
};
use crate::{catalog::matches_search, cli::icloud, devices, filter::Filter};

impl App {
    pub(super) fn filter(&self) -> Filter {
        Filter {
            only: FILTERS[self.filter].1.into_iter().collect(),
        }
    }

    pub(super) fn has_categories(&self) -> bool {
        match self.tab {
            Tab::Scan | Tab::Icloud | Tab::Releases => true,
            Tab::Updates => self.device.is_none(),
            Tab::Jailbreak | Tab::Install => false,
        }
    }

    pub(super) fn count(&self, filter: &Filter) -> usize {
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
                        && matches_search(device, &self.search)
                })
                .count(),
        }
    }

    pub(super) fn change_filter(&mut self, by: usize) {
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

    pub(super) fn shown_found(&self) -> impl Iterator<Item = &devices::Found> {
        let filter = self.filter();
        self.found.iter().filter(move |found| found.passes(&filter))
    }

    pub(super) fn show_found(&mut self) {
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

    pub(super) fn shown_icloud(&self) -> impl Iterator<Item = &(u32, RemoteDevice)> {
        let filter = self.filter();
        self.icloud_devices
            .iter()
            .filter(move |(_, device)| filter.allows_identifier(device.identifier.as_deref()))
    }

    pub(super) fn show_icloud(&mut self) {
        let groups = grouped(self.shown_icloud().map(|(profile, device)| {
            let heading = format!("Account {profile}");
            (heading, icloud::row(device).to_vec())
        }));
        self.icloud.set(groups);
    }

    pub(super) fn show_releases(&mut self) {
        let filter = self.filter();
        let shown = self
            .all_releases
            .iter()
            .filter(|(_, release)| filter.allows_systems(&release.systems));
        let groups = grouped(shown.map(|(date, release)| (date.clone(), release_row(release))));
        self.releases.set(groups);
    }

    pub(super) fn filter_models(&mut self) {
        let filter = self.filter();
        let mut shown: Vec<&Device> = self
            .catalog
            .iter()
            .filter(|device| {
                filter.allows_identifier(Some(&device.identifier))
                    && matches_search(device, &self.search)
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

    pub(super) fn show_jailbreak(&mut self) {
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

    pub(super) fn set_install(&mut self, versions: Vec<Vec<String>>) {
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
}
