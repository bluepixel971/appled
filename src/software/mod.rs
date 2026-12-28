//! Installs and removes Apple's Windows software. Everything that is run must carry a valid
//! signature by Apple, wherever its address came from.

mod cabinet;
mod download;
pub mod remove;
mod windows;

use std::{
    env, fs,
    io::{self, IsTerminal},
    process::Command,
};

use appled::ipsw::{Client, ITunes};
use clap::ValueEnum;

use crate::{
    Result,
    output::{print_json, print_table, prompt},
    platform,
};
use cabinet::{DRIVER_FILE, extract_driver};
use download::{download, is_apple};
use windows::{CANCELLED, RESTART_NEEDED, start, verify};

/// Apple's permanent addresses for the current version
const LATEST_64: &str = "https://www.apple.com/itunes/download/win64";
const LATEST_32: &str = "https://www.apple.com/itunes/download/win32";

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Product {
    /// iTunes, including the driver
    Itunes,
    /// iCloud for Windows, from the Microsoft Store
    Icloud,
    /// Only the USB driver and device service for iPhone, iPad and iPod
    Driver,
    /// Apple Devices, the successor of iTunes for managing devices, from the Microsoft Store
    AppleDevices,
}

#[derive(clap::Args)]
pub struct Options {
    /// What to install
    product: Product,
    /// iTunes version, e.g. 12.9 (default: the latest)
    #[arg(long)]
    version: Option<String>,
    /// List the iTunes versions and pick one
    #[arg(long, conflicts_with = "version")]
    list: bool,
    /// Save the installer in the current folder without running it
    #[arg(long)]
    download_only: bool,
    /// Do not ask for confirmation
    #[arg(long)]
    yes: bool,
}

impl Options {
    pub fn new(product: Product, version: Option<String>) -> Self {
        Self {
            product,
            version,
            list: false,
            download_only: false,
            yes: false,
        }
    }
}

pub fn run(client: &Client, mut options: Options, json: bool) -> Result<()> {
    if options.product != Product::Itunes && (options.version.is_some() || options.list) {
        return Err("only iTunes has several versions to choose from".into());
    }
    if options.list {
        let versions = client.itunes()?;
        if json {
            return print_json(&versions);
        }
        print_table(
            ["#", "VERSION", "RELEASED"],
            std::iter::once(["0".into(), "latest".into(), "from apple.com".into()]).chain(
                versions.iter().enumerate().map(|(index, itunes)| {
                    [
                        (index + 1).to_string(),
                        itunes.version.clone(),
                        itunes.released().unwrap_or("-").to_owned(),
                    ]
                }),
            ),
        )?;
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Ok(());
        }
        let answer = prompt("\nNumber to install (Enter to cancel): ")?;
        if answer.is_empty() {
            return Ok(());
        }
        let number: usize = answer
            .parse()
            .map_err(|_| format!("{answer:?} is not a number from the list"))?;
        if number > 0 {
            let itunes = versions
                .get(number - 1)
                .ok_or_else(|| format!("there is no number {number} in the list"))?;
            options.version = Some(itunes.version.clone());
        }
    }

    if !options.download_only
        && let Some(helper) = platform::windows_helper()
    {
        let product = options.product.to_possible_value();
        let product = product.as_ref().map_or("", |value| value.get_name());
        let mut arguments = vec!["install", product];
        if let Some(version) = &options.version {
            arguments.extend(["--version", version]);
        }
        if options.yes {
            arguments.push("--yes");
        }
        return platform::run_helper(&helper, &arguments);
    }
    if !cfg!(windows) && !(options.download_only && uses_installer(options.product)) {
        return Err(if cfg!(target_os = "macos") {
            "macOS already includes the driver and iCloud, and Finder replaces iTunes"
        } else {
            "Apple has no software for Linux; for iPhone and iPad support install the \
             \"usbmuxd\" package, e.g. `sudo apt install usbmuxd`"
        }
        .into());
    }
    match options.product {
        Product::Icloud => store("iCloud", "9PKTQ5699M62", &options),
        Product::AppleDevices => store("Apple Devices", "9NP83LWLPZ9K", &options),
        Product::Itunes | Product::Driver => installer(client, &options),
    }
}

fn uses_installer(product: Product) -> bool {
    matches!(product, Product::Itunes | Product::Driver)
}

fn installer(client: &Client, options: &Options) -> Result<()> {
    let driver_only = options.product == Product::Driver;
    let wide = !cfg!(target_arch = "x86");
    let (label, url) = match &options.version {
        Some(version) if version != "latest" => {
            let itunes = client
                .itunes()?
                .into_iter()
                .find(|itunes| itunes.version == *version)
                .ok_or_else(|| {
                    format!("no iTunes {version}; see `appled install itunes --list`")
                })?;
            let url = installer_url(&itunes, wide)
                .ok_or_else(|| format!("iTunes {version} has no download for this computer"))?;
            (format!("iTunes {version}"), url)
        }
        _ => (
            "the latest iTunes".to_owned(),
            if wide { LATEST_64 } else { LATEST_32 }.to_owned(),
        ),
    };
    if driver_only && !wide {
        return Err("the driver on its own is only available for 64-bit Windows".into());
    }
    if !is_apple(&url) {
        return Err(format!("refusing to download from {url}: not an Apple address").into());
    }

    let what = if driver_only {
        "Apple's device driver (Apple Mobile Device Support)"
    } else {
        &label
    };
    if !options.download_only && !options.yes {
        println!("This downloads {label} from Apple (about 200 MB) and installs {what}.");
        if !prompt("Continue? [y/N] ")?.eq_ignore_ascii_case("y") {
            println!("Nothing was changed.");
            return Ok(());
        }
    }

    // Deleted when this function returns.
    let folder = tempfile::tempdir()?;
    let setup = folder.path().join("iTunesSetup.exe");
    download(&url, &setup)?;
    let file = if driver_only {
        println!("Extracting the driver...");
        verify(&setup)?;
        extract_driver(&setup, folder.path())?
    } else {
        setup
    };
    verify(&file)?;

    if options.download_only {
        let name = match (&options.version, driver_only) {
            (_, true) => DRIVER_FILE.to_owned(),
            (Some(version), _) => format!("iTunes-{version}-Setup.exe"),
            (None, _) => "iTunes-latest-Setup.exe".to_owned(),
        };
        let target = env::current_dir()?.join(name);
        if target.exists() {
            return Err(format!("{} already exists", target.display()).into());
        }
        fs::copy(&file, &target)?;
        println!("Saved {}", target.display());
        return Ok(());
    }

    println!("Installing {what}. Windows may ask for permission...");
    match start(&file)? {
        0 => println!("Installed {what}."),
        RESTART_NEEDED => println!("Installed {what}. Restart Windows to finish."),
        CANCELLED => return Err("the installation was cancelled".into()),
        code => return Err(format!("the installer failed with code {code}").into()),
    }
    if driver_only {
        println!("Unplug your device, plug it in again and tap Trust. Then run `appled scan`.");
    }
    Ok(())
}

fn installer_url(itunes: &ITunes, wide: bool) -> Option<String> {
    let url = if wide { &itunes.url_64 } else { &itunes.url };
    url.clone().filter(|url| !url.is_empty())
}

fn store(name: &str, id: &str, options: &Options) -> Result<()> {
    if options.download_only {
        return Err(format!("{name} comes from the Microsoft Store and cannot be saved").into());
    }
    println!("Installing {name} from the Microsoft Store...");
    // Without the accept options, so that winget shows its terms.
    let result = Command::new("winget")
        .args(["install", "--id", id, "--source", "msstore"])
        .status();
    match result {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(format!("winget did not install {name}").into()),
        Err(_) => {
            platform::open_url(&format!("ms-windows-store://pdp/?ProductId={id}"))?;
            println!("Opened {name} in the Microsoft Store; choose Install there.");
            Ok(())
        }
    }
}
