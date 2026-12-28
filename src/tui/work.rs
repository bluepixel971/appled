//! Slow work, in threads that report back with a [`Message`].

use std::{thread, time::Duration};

use appled::{
    icloud::RemoteDevice,
    ipsw::{Client, Device, FirmwareKind},
};
use ratatui::widgets::TableState;

use super::{
    app::{App, Message},
    rows::by_major_version,
};
use crate::{
    Result,
    cli::{auth, icloud},
    devices::{POLL_INTERVAL, Watcher},
    filter::Filter,
    software::remove,
    update,
};

const RELEASES_INTERVAL: Duration = Duration::from_secs(30 * 60);

impl App {
    pub(super) fn spawn(&self, work: impl FnOnce(&Client) -> Message + Send + 'static) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            // Fails only when the interface is already closed.
            let _ = sender.send(work(&Client::new()));
        });
    }

    pub(super) fn watch_devices(&self) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            let client = Client::new();
            let mut watcher = Watcher::new(&client, Filter::default());
            loop {
                let (found, log) = watcher.poll();
                if sender.send(Message::Scan(found, log)).is_err() {
                    return;
                }
                thread::sleep(POLL_INTERVAL);
            }
        });
    }

    pub(super) fn load_icloud(&mut self) {
        self.icloud.note = "contacting Apple...".into();
        self.spawn(|_| load_icloud());
    }

    pub(super) fn play_sound(&mut self, profile: u32, device: RemoteDevice) {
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

    pub(super) fn sign_out(&mut self, profile: u32) {
        self.icloud.note = "signing out...".into();
        self.icloud.set(Vec::new());
        self.icloud_devices.clear();
        let sender = self.sender.clone();
        self.spawn(move |_| {
            let result = icloud::profiles().and_then(|all| auth::sign_out(&all, profile));
            // Fails only when the interface is already closed.
            let _ = sender.send(Message::Log(match result {
                Ok(true) => format!("signed out of account {profile}"),
                Ok(false) => format!("removed account {profile}; Apple did not confirm it"),
                Err(err) => format!("error: {err}"),
            }));
            load_icloud()
        });
    }

    pub(super) fn load_catalog(&self) {
        self.spawn(|client| Message::Catalog(client.devices().map_err(|err| err.to_string())));
    }

    pub(super) fn load_firmwares(&mut self, device: Device) {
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

    pub(super) fn load_releases(&self) {
        self.spawn(load_releases);
    }

    /// Loads the releases now and then, to notice new ones.
    pub(super) fn watch_releases(&self) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            while sender.send(load_releases(&Client::new())).is_ok() {
                thread::sleep(RELEASES_INTERVAL);
            }
        });
    }

    pub(super) fn update_appled(&self) {
        self.spawn(|_| match update::auto() {
            Ok(Some(version)) => Message::Updated(version.to_string()),
            Ok(None) => Message::Nothing,
            Err(err) => Message::Log(format!("warning: no automatic update: {err}")),
        });
    }

    pub(super) fn load_installed(&self) {
        self.spawn(|_| Message::Installed(remove::installed().map_err(|err| err.to_string())));
    }

    pub(super) fn load_itunes(&self) {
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
}

fn load_releases(client: &Client) -> Message {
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
}

fn load_icloud() -> Message {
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
}
