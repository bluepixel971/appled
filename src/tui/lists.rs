//! Fills the lists from what is known, within the chosen category.

use std::cmp::Reverse;

use appled::{detect::Connection, family::Family, icloud::RemoteDevice, ipsw::Device, jailbreak};
use ratatui::widgets::TableState;

use super::{
    app::{App, FILTERS, Tab},
    list::grouped,
    rows::{generation, line, release_row},
};
use crate::{
    catalog::{jailbreak_cells, matches_search},
    cli::icloud,
    devices,
    filter::Filter,
};

impl App {
    pub(super) fn filter(&self) -> Filter {
        Filter {
            only: FILTERS[self.filter].1.into_iter().collect(),
        }
    }

    pub(super) fn has_categories(&self) -> bool {
        match self.tab {
            Tab::Scan | Tab::Icloud | Tab::Releases | Tab::Jailbreak => true,
            Tab::Updates => self.device.is_none(),
            Tab::Software => false,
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
            Tab::Jailbreak => jailbreak::tools()
                .iter()
                .filter(|tool| {
                    let wanted = |device: &str| filter.allows_identifier(Some(device));
                    tool.covers(wanted).is_some()
                })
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

    pub(super) fn set_filter(&mut self, filter: usize) {
        if !self.has_categories() {
            return;
        }
        self.filter = filter % FILTERS.len();
        for list in [&mut self.models, &mut self.releases, &mut self.jailbreak] {
            list.state = TableState::default();
        }
        self.show_found();
        self.show_icloud();
        self.show_jailbreak();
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
            let [jailbreak, versions] = jailbreak_cells(&device.identifier);
            let row = vec![
                device.name.clone(),
                jailbreak,
                versions,
                device.identifier.clone(),
            ];
            (line(device).1.to_owned(), row)
        }));
        self.models.set(groups);
        if !self.catalog.is_empty() {
            self.models.note = "no match".into();
        }
    }

    pub(super) fn show_jailbreak(&mut self) {
        let mut opens = Vec::new();
        let mut present = Vec::new();
        for found in self.shown_found() {
            let Some(identifier) = found.device.identifier.as_deref() else {
                continue;
            };
            let version = found.device.os_version.as_deref();
            let Some(availability) = jailbreak::availability(identifier, version) else {
                continue;
            };
            let [_, name, _, model, os, ..] = found.row();
            let device = if model == "-" { name } else { model };
            let mut tools = version
                .into_iter()
                .flat_map(|version| jailbreak::tools_for(identifier, version))
                .peekable();
            if tools.peek().is_none() {
                present.push(vec![
                    availability.to_string(),
                    os.clone(),
                    "-".into(),
                    device.clone(),
                ]);
                opens.push(None);
            }
            for tool in tools {
                present.push(vec![
                    tool.name.clone(),
                    os.clone(),
                    tool.kind.clone(),
                    device.clone(),
                ]);
                opens.push(Some(tool));
            }
        }
        let mut groups = vec![("Your devices".to_owned(), present)];

        let filter = self.filter();
        for (family, heading) in [
            (Family::IPhone, "iPhone"),
            (Family::IPad, "iPad"),
            (Family::AppleTv, "Apple TV"),
            (Family::HomePod, "HomePod"),
            (Family::Watch, "Apple Watch"),
            (Family::IPod, "iPod touch"),
        ] {
            let wanted = |device: &str| {
                Family::of(device) == Some(family) && filter.allows_identifier(Some(device))
            };
            let mut rows = Vec::new();
            for tool in jailbreak::tools() {
                if let Some((models, versions)) = tool.covers(wanted) {
                    rows.push(vec![
                        tool.name.clone(),
                        versions.to_string(),
                        tool.kind.clone(),
                        format!("{models} {}", if models == 1 { "model" } else { "models" }),
                    ]);
                    opens.push(Some(tool));
                }
            }
            groups.push((heading.to_owned(), rows));
        }
        self.jailbreak_tools = opens;
        self.jailbreak.note = "no jailbreak is known for these".into();
        self.jailbreak.set(groups);
    }

    pub(super) fn show_software(&mut self) {
        let fixed = [
            [
                "Apple Driver",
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
        let installed = self.installed.iter().map(|program| {
            [&program.name, &program.version, "-", "press x to remove"]
                .map(str::to_owned)
                .to_vec()
        });
        self.software.set(vec![
            ("Installed".into(), installed.collect()),
            ("Available".into(), rows),
            ("Older versions of iTunes".into(), self.itunes.clone()),
        ]);
    }
}
