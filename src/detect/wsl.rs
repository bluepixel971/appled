//! Linux inside Windows (WSL) reaches neither USB nor the local network, but it can
//! run Windows programs. There, the Windows version of appled does the looking.

use std::{
    env, fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use super::Scan;

pub const PROGRAM: &str = "appled.exe";
/// The hidden command that prints a [`Scan`] as a line of JSON, again and again
pub const COMMAND: &str = "detect-stream";

pub fn is_wsl() -> bool {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .is_ok_and(|release| release.to_lowercase().contains("microsoft"))
}

/// The Windows version, next to this program or in the PATH, which includes Windows' own.
pub fn helper() -> Option<PathBuf> {
    let own = env::current_exe().ok();
    let own = own.as_deref().and_then(|path| path.parent());
    let path = env::var_os("PATH").unwrap_or_default();
    own.map(PathBuf::from)
        .into_iter()
        .chain(env::split_paths(&path))
        .map(|folder| folder.join(PROGRAM))
        .find(|file| file.is_file())
}

pub struct Bridge {
    child: Child,
    /// None until the Windows version has reported for the first time
    latest: Arc<Mutex<Option<Scan>>>,
}

impl Bridge {
    pub fn start() -> Result<Self, String> {
        let helper = helper().ok_or_else(|| {
            format!("WSL cannot see devices by itself; put {PROGRAM} next to appled or in the PATH")
        })?;
        let mut child = Command::new(helper)
            .arg(COMMAND)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| format!("could not start {PROGRAM}: {err}"))?;
        let output = child.stdout.take().ok_or("no output")?;
        let latest = Arc::new(Mutex::new(None));
        let shared = Arc::clone(&latest);
        thread::spawn(move || {
            let set = |scan| *shared.lock().unwrap_or_else(PoisonError::into_inner) = Some(scan);
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Ok(scan) = serde_json::from_str(&line) {
                    set(scan);
                }
            }
            set(Scan {
                devices: Vec::new(),
                warnings: vec![format!(
                    "{PROGRAM} stopped; is it the same version as appled?"
                )],
            });
        });
        Ok(Self { child, latest })
    }

    pub fn latest(&self) -> Option<Scan> {
        self.latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        // It may already have ended.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
