//! Downloads and installs Apple's Windows software. Everything that is run must
//! carry a valid signature by Apple, wherever its address came from.

use std::{
    env,
    fs::{self, File},
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

use appled::ipsw::{Client, ITunes};
use clap::ValueEnum;
use ureq::Agent;

use super::{Result, icloud::prompt, print_json, print_table};

/// Apple's permanent addresses for the current version
const LATEST_64: &str = "https://www.apple.com/itunes/download/win64";
const LATEST_32: &str = "https://www.apple.com/itunes/download/win32";
const DRIVER_FILE: &str = "AppleMobileDeviceSupport64.msi";
const TIMEOUT: Duration = Duration::from_secs(60 * 60);
const RESTART_NEEDED: i32 = 3010;
const CANCELLED: i32 = 1602;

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

/// Whether the address leads to Apple itself.
fn is_apple(url: &str) -> bool {
    url.parse::<ureq::http::Uri>().is_ok_and(|uri| {
        uri.host()
            .is_some_and(|host| host == "apple.com" || host.ends_with(".apple.com"))
    })
}

fn download(url: &str, target: &Path) -> Result<()> {
    let config = Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .timeout_connect(Some(Duration::from_secs(30)))
        .user_agent(concat!("appled/", env!("CARGO_PKG_VERSION")))
        .build();
    let agent: Agent = config.into();
    let mut response = agent
        .get(url)
        .call()
        .map_err(|err| format!("download failed: {err}"))?;
    let total = response.body().content_length();
    let mut reader = response.body_mut().as_reader();
    let mut file = File::create(target)?;
    let mut buffer = vec![0; 256 * 1024];
    let mut done = 0u64;
    let mut progress = Progress::new(total);
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|err| format!("download failed: {err}"))?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])?;
        done += count as u64;
        progress.show(done);
    }
    progress.finish(done);
    if total.is_some_and(|total| total != done) {
        return Err("the download is incomplete".into());
    }
    Ok(())
}

struct Progress {
    total: Option<u64>,
    shown: Instant,
    visible: bool,
}

impl Progress {
    fn new(total: Option<u64>) -> Self {
        Self {
            total,
            shown: Instant::now(),
            visible: io::stderr().is_terminal(),
        }
    }

    fn show(&mut self, done: u64) {
        if self.visible && self.shown.elapsed() > Duration::from_millis(100) {
            self.shown = Instant::now();
            self.draw(done);
        }
    }

    fn finish(&self, done: u64) {
        if self.visible {
            self.draw(done);
            eprintln!();
        }
    }

    fn draw(&self, done: u64) {
        const WIDTH: u64 = 30;
        let megabytes = done / 1_000_000;
        match self.total.filter(|total| *total > 0) {
            Some(total) => {
                let filled = (done * WIDTH / total).min(WIDTH) as usize;
                eprint!(
                    "\r[{}{}] {:3}%  {megabytes} / {} MB",
                    "#".repeat(filled),
                    ".".repeat(WIDTH as usize - filled),
                    done * 100 / total,
                    total / 1_000_000
                );
            }
            None => eprint!("\r{megabytes} MB"),
        }
    }
}

/// Fails unless the file has a valid signature by Apple.
fn verify(file: &Path) -> Result<()> {
    if !cfg!(windows) {
        eprintln!("warning: signatures can only be checked on Windows");
        return Ok(());
    }
    let output = powershell(
        "$s = Get-AuthenticodeSignature -LiteralPath $env:APPLED_FILE; \
         $s.Status; $s.SignerCertificate.Subject",
        file,
    )
    .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    if !is_signed_by_apple(&text) {
        return Err("the file has no valid signature by Apple; not using it".into());
    }
    Ok(())
}

/// Checks the status and certificate subject, one per line.
fn is_signed_by_apple(output: &str) -> bool {
    let mut lines = output.lines().map(str::trim);
    lines.next() == Some("Valid")
        && lines
            .next()
            .is_some_and(|subject| subject.split(", ").any(|part| part == "O=Apple Inc."))
}

/// Runs an installer and returns its exit code.
fn start(file: &Path) -> Result<i32> {
    // Start-Process asks for administrator rights where needed.
    let script = if file.extension().is_some_and(|extension| extension == "msi") {
        "$p = Start-Process msiexec.exe -Verb RunAs -Wait -PassThru \
         -ArgumentList '/i', ('\"' + $env:APPLED_FILE + '\"'), '/passive', '/norestart'; \
         exit $p.ExitCode"
    } else {
        "$p = Start-Process -FilePath $env:APPLED_FILE -Wait -PassThru; exit $p.ExitCode"
    };
    let script =
        format!("$ErrorActionPreference = 'Stop'; try {{ {script} }} catch {{ exit {CANCELLED} }}");
    let status = powershell(&script, file).status()?;
    Ok(status.code().unwrap_or(-1))
}

/// The file is handed over in the environment, so its name is never read as code.
fn powershell(script: &str, file: &Path) -> Command {
    let mut command = Command::new(system_program(r"WindowsPowerShell\v1.0\powershell.exe"));
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("APPLED_FILE", file)
        // Set by PowerShell 7, and keeps this older one from finding its modules
        .env_remove("PSModulePath");
    command
}

fn system_program(name: &str) -> PathBuf {
    let root = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&root).join("System32").join(name)
}

/// The iTunes installer is a program with a cabinet archive attached.
fn extract_driver(setup: &Path, folder: &Path) -> Result<PathBuf> {
    let bytes = fs::read(setup)?;
    let archive = find_cabinet(&bytes).ok_or("found no driver in the installer")?;
    let cabinet = folder.join("setup.cab");
    fs::write(&cabinet, archive)?;
    let status = Command::new(system_program("expand.exe"))
        .arg(&cabinet)
        .arg(format!("-F:{DRIVER_FILE}"))
        .arg(folder)
        .stdout(std::process::Stdio::null())
        .status()?;
    let driver = folder.join(DRIVER_FILE);
    if !status.success() || !driver.exists() {
        return Err("could not extract the driver from the installer".into());
    }
    Ok(driver)
}

fn find_cabinet(bytes: &[u8]) -> Option<&[u8]> {
    // Signature, four zero bytes, total size, four zero bytes
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    (0..bytes.len().saturating_sub(16)).find_map(|start| {
        if !bytes[start..].starts_with(b"MSCF") || word(start + 4)? != 0 || word(start + 12)? != 0 {
            return None;
        }
        let size = word(start + 8)? as usize;
        (size > 36).then(|| bytes.get(start..start.checked_add(size)?))?
    })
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
            crate::platform::open_url(&format!("ms-windows-store://pdp/?ProductId={id}"))?;
            println!("Opened {name} in the Microsoft Store; choose Install there.");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_trusts_apple() {
        assert!(is_apple("https://secure-appldnld.apple.com/x.exe"));
        for bad in [
            "https://apple.com.evil.net/x",
            "https://evilapple.com/x",
            "https://apple.com@evil.net/x",
            "x",
        ] {
            assert!(!is_apple(bad), "{bad}");
        }
        let subject = "CN=Apple Inc., O=Apple Inc., L=Cupertino, S=California, C=US";
        assert!(is_signed_by_apple(&format!("Valid\r\n{subject}\r\n")));
        assert!(!is_signed_by_apple(&format!(
            "HashMismatch\r\n{subject}\r\n"
        )));
        assert!(!is_signed_by_apple("Valid\r\nCN=Apple Inc., O=Someone\r\n"));
        assert!(!is_signed_by_apple(""));
    }

    #[test]
    fn finds_the_attached_cabinet() {
        let mut cabinet = b"MSCF\0\0\0\0\x28\0\0\0\0\0\0\0".to_vec();
        cabinet.resize(0x28, 7);
        // A mention of the signature that is not an archive comes first.
        let mut file = b"code MSCF text that goes on for a while".to_vec();
        file.extend(&cabinet);
        file.extend(b"certificate");
        assert_eq!(find_cabinet(&file), Some(&cabinet[..]));
        assert_eq!(find_cabinet(b"MSCF"), None);
    }
}
