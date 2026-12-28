//! Finds and removes Apple's Windows software.

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use super::windows::{CANCELLED, RESTART_NEEDED, administrator};
use crate::{
    Result,
    output::{print_json, print_table, prompt},
    platform,
};

const NOT_INSTALLED: i32 = 1605;

/// Classic programs are in the registry, those from the Microsoft Store are packages.
const LIST_SCRIPT: &str = r"
$ErrorActionPreference = 'SilentlyContinue'
$found = @()
$places = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
    'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
foreach ($entry in Get-ItemProperty $places) {
    if ($entry.Publisher -like 'Apple Inc*') {
        $found += @{ name = [string]$entry.DisplayName; version = [string]$entry.DisplayVersion; id = [string]$entry.PSChildName; store = $false }
    }
}
foreach ($package in Get-AppxPackage -Name 'AppleInc.*') {
    $found += @{ name = [string]$package.Name; version = [string]$package.Version; id = [string]$package.PackageFullName; store = $true }
}
[Console]::OutputEncoding = [Text.Encoding]::UTF8
ConvertTo-Json -Compress -InputObject @($found)
";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Removable {
    Itunes,
    /// iCloud for Windows
    Icloud,
    /// The USB driver and device service, which iTunes also needs
    Driver,
    AppleDevices,
    /// What iTunes leaves behind: Bonjour, Apple Application Support, Apple Software Update
    Extras,
}

#[derive(clap::Args)]
pub struct Options {
    /// What to remove (default: list what is installed)
    product: Option<Removable>,
    /// Do not ask for confirmation
    #[arg(long)]
    yes: bool,
}

impl Options {
    pub fn new(product: Removable) -> Self {
        Self {
            product: Some(product),
            yes: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub product: Removable,
    pub name: String,
    pub version: String,
    id: String,
    /// From the Microsoft Store
    store: bool,
}

pub fn run(options: &Options, json: bool) -> Result<()> {
    let installed = installed()?;
    let Some(product) = options.product else {
        if json {
            return print_json(&installed);
        }
        if installed.is_empty() {
            println!("{}", nothing());
            return Ok(());
        }
        print_table(
            ["REMOVE WITH", "NAME", "VERSION"],
            installed
                .into_iter()
                .map(|program| [argument(program.product), program.name, program.version]),
        )?;
        println!("\nRemove one with `appled uninstall <NAME>`, e.g. `appled uninstall itunes`.");
        return Ok(());
    };
    let chosen: Vec<Program> = installed
        .into_iter()
        .filter(|program| program.product == product)
        .collect();
    if chosen.is_empty() {
        return Err(format!("{} is not installed", argument(product)).into());
    }

    println!("This removes from Windows:");
    for program in &chosen {
        println!("  {} {}", program.name, program.version);
    }
    match product {
        Removable::Driver => println!("Windows and iTunes then no longer reach iPhones and iPads."),
        Removable::Extras => println!("Other programs may use Bonjour to find printers."),
        _ => {}
    }
    if !options.yes && !prompt("Continue? [y/N] ")?.eq_ignore_ascii_case("y") {
        println!("Nothing was changed.");
        return Ok(());
    }
    if let Some(helper) = platform::windows_helper() {
        return platform::run_helper(&helper, &["uninstall", &argument(product), "--yes"]);
    }
    for program in &chosen {
        println!(
            "Removing {}. Windows may ask for permission...",
            program.name
        );
        remove(program)?;
    }
    Ok(())
}

fn nothing() -> &'static str {
    if cfg!(windows) || platform::windows_helper().is_some() {
        "No Apple software is installed in Windows."
    } else {
        "appled only installs and removes Apple software on Windows."
    }
}

/// Empty outside Windows.
pub fn installed() -> Result<Vec<Program>> {
    if let Some(helper) = platform::windows_helper() {
        let output = std::process::Command::new(helper)
            .args(["uninstall", "--json"])
            .output()?;
        return serde_json::from_slice(&output.stdout)
            .map_err(|_| "appled.exe gave no answer; is it the same version as appled?".into());
    }
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    let output = platform::powershell(LIST_SCRIPT).output()?;
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn parse(text: &str) -> Result<Vec<Program>> {
    #[derive(Deserialize)]
    struct Entry {
        name: String,
        version: String,
        id: String,
        store: bool,
    }

    let entries: Vec<Entry> = serde_json::from_str(text.trim().trim_start_matches('\u{feff}'))
        .map_err(|err| format!("could not read the list of installed programs: {err}"))?;
    Ok(entries
        .into_iter()
        .filter_map(|entry| {
            let (product, name) = match entry.name.as_str() {
                "iTunes" => (Removable::Itunes, None),
                "AppleInc.iTunes" => (Removable::Itunes, Some("iTunes (Store)")),
                "iCloud" => (Removable::Icloud, None),
                "AppleInc.iCloud" => (Removable::Icloud, Some("iCloud (Store)")),
                "AppleInc.AppleDevices" => (Removable::AppleDevices, Some("Apple Devices")),
                "Apple Mobile Device Support" => (Removable::Driver, None),
                "Bonjour" | "Apple Software Update" => (Removable::Extras, None),
                name if name.starts_with("Apple Application Support") => (Removable::Extras, None),
                // Boot Camp drivers, for example, are better left alone.
                _ => return None,
            };
            Some(Program {
                product,
                name: name.map_or(entry.name.clone(), str::to_owned),
                version: entry.version,
                id: entry.id,
                store: entry.store,
            })
        })
        .collect())
}

fn remove(program: &Program) -> Result<()> {
    let name = &program.name;
    let code = if program.store {
        platform::powershell(
            "$ErrorActionPreference = 'Stop'; \
             try { Remove-AppxPackage -Package $env:APPLED_ID } catch { exit 1 }",
        )
        .env("APPLED_ID", &program.id)
        .status()?
        .code()
        .unwrap_or(-1)
    } else if is_product_code(&program.id) {
        administrator(
            "msiexec.exe",
            &["/x", &program.id, "/passive", "/norestart"],
        )?
    } else {
        return Err(format!("remove {name} in Settings > Apps > Installed apps").into());
    };
    match code {
        0 | NOT_INSTALLED => println!("Removed {name}."),
        RESTART_NEEDED => println!("Removed {name}. Restart Windows to finish."),
        CANCELLED => return Err("the removal was cancelled".into()),
        code => return Err(format!("could not remove {name} (code {code})").into()),
    }
    Ok(())
}

/// `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`
fn is_product_code(id: &str) -> bool {
    id.len() == 38
        && id.starts_with('{')
        && id.ends_with('}')
        && id[1..37].chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn argument(product: Removable) -> String {
    product
        .to_possible_value()
        .map(|value| value.get_name().to_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_what_can_be_removed() {
        let text = r#"[
            {"name":"iTunes","version":"12.13","id":"{0A1B2C3D-0000-1111-2222-333344445555}","store":false},
            {"name":"Apple Application Support (64-bit)","version":"8","id":"x","store":false},
            {"name":"Boot Camp Services","version":"6","id":"y","store":false},
            {"name":"AppleInc.AppleDevices","version":"1","id":"AppleInc.AppleDevices_1","store":true}
        ]"#;
        let programs = parse(text).unwrap();
        let products: Vec<_> = programs.iter().map(|program| program.product).collect();
        assert_eq!(
            products,
            [
                Removable::Itunes,
                Removable::Extras,
                Removable::AppleDevices
            ]
        );
        assert_eq!(programs[2].name, "Apple Devices");
        assert!(parse("[]").unwrap().is_empty());
    }

    #[test]
    fn only_passes_product_codes_to_the_installer() {
        assert!(is_product_code("{0A1B2C3D-0000-1111-2222-333344445555}"));
        for bad in ["iTunes", "", "{0A1B2C3D-0000-1111-2222-33334444 /qn}"] {
            assert!(!is_product_code(bad), "{bad}");
        }
    }
}
