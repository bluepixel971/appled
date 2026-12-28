//! `devices`, `identify`, `updates` and `releases`

use std::io::{self, Write};

use appled::ipsw::{Client, Device, Firmware, FirmwareKind};
use serde::Serialize;

use crate::{
    Result,
    catalog::{
        BUILD_HEADER, Build, UpdateKind, fetch_releases, fetch_updates, find_device,
        group_by_build, identified, jailbreak_cells, matches_search,
    },
    filter::Filter,
    output::{print_json, print_table},
};

pub fn devices(client: &Client, search: Option<&str>, filter: &Filter, json: bool) -> Result<()> {
    let mut devices = client.devices()?;
    devices.retain(|device| filter.allows_identifier(Some(&device.identifier)));
    if let Some(search) = search {
        devices.retain(|device| matches_search(device, search));
        if devices.is_empty() {
            return Err(format!("no device matches {search:?}").into());
        }
    }
    if json {
        return print_json(&devices);
    }
    print_table(
        ["IDENTIFIER", "NAME", "JAILBREAK", "ON VERSIONS"],
        devices.into_iter().map(|device| {
            let [jailbreak, versions] = jailbreak_cells(&device.identifier);
            [device.identifier, device.name, jailbreak, versions]
        }),
    )
}

pub fn identify(client: &Client, model_number: &str, json: bool) -> Result<()> {
    let device = identified(client, model_number)?;
    if json {
        return print_json(&device);
    }
    print_table(["IDENTIFIER", "NAME"], [[device.identifier, device.name]])
}

pub fn updates(
    client: &Client,
    query: &str,
    kind: UpdateKind,
    signed: bool,
    json: bool,
) -> Result<()> {
    #[derive(Serialize)]
    struct Output<'a> {
        #[serde(flatten)]
        device: &'a Device,
        #[serde(skip_serializing_if = "Option::is_none")]
        ipsw: Option<Vec<Firmware>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ota: Option<Vec<Firmware>>,
    }

    let device = find_device(client, query)?;
    let (ipsw, ota) = fetch_updates(client, &device, kind, signed)?;
    if json {
        return print_json(&Output {
            device: &device,
            ipsw,
            ota,
        });
    }

    writeln!(io::stdout(), "{} ({})", device.name, device.identifier)?;
    let mut any = false;
    for (kind, firmwares) in [(FirmwareKind::Ipsw, ipsw), (FirmwareKind::Ota, ota)] {
        let builds = group_by_build(firmwares.as_deref().unwrap_or_default());
        if builds.is_empty() {
            continue;
        }
        any = true;
        let title = match kind {
            FirmwareKind::Ipsw => "Restore images (IPSW)",
            FirmwareKind::Ota => "Over-the-air updates (OTA)",
        };
        writeln!(io::stdout(), "\n{title}: {}", builds.len())?;
        print_table(BUILD_HEADER, builds.iter().map(Build::row))?;
    }
    if !any {
        writeln!(io::stdout(), "\nNo matching updates.")?;
    }
    Ok(())
}

pub fn releases(client: &Client, days: usize, filter: &Filter, json: bool) -> Result<()> {
    let release_days = fetch_releases(client, days, filter)?;
    if json {
        return print_json(&release_days);
    }
    if release_days.is_empty() {
        println!("ipsw.me lists no such releases.");
        return Ok(());
    }
    print_table(
        ["DATE", "RELEASE", "FILES"],
        release_days.into_iter().flat_map(|day| {
            let date = day.date;
            day.releases
                .into_iter()
                .map(move |r| [date.clone(), r.label(), r.count.to_string()])
        }),
    )
}
