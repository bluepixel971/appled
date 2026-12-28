//! OS-specific code. Each module exposes the same items; only the one for the
//! target OS is compiled.

use std::{
    env, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod imp;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
compile_error!("appled supports Windows, macOS and Linux only");

pub use imp::NAME;

/// Per-user config directory for appled. It is not created here.
pub fn config_dir() -> Option<PathBuf> {
    imp::config_base().map(|base| base.join(env!("CARGO_PKG_NAME")))
}

/// In WSL, the Windows version of appled, which does what Linux cannot do there.
pub fn windows_helper() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    if appled::detect::wsl::is_wsl() {
        return appled::detect::wsl::helper();
    }
    None
}

/// Runs the Windows version in this terminal.
pub fn run_helper(helper: &Path, arguments: &[&str]) -> crate::Result<()> {
    let status = Command::new(helper).args(arguments).status()?;
    if !status.success() {
        // It has printed the reason.
        return Err("the Windows version of appled did not finish".into());
    }
    Ok(())
}

/// Windows PowerShell, which every Windows has. Pass values in the environment, so
/// that they are never read as code.
pub fn powershell(script: &str) -> Command {
    let mut command = Command::new(system_program(r"WindowsPowerShell\v1.0\powershell.exe"));
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        // Set by PowerShell 7, and keeps this older one from finding its modules
        .env_remove("PSModulePath");
    command
}

/// A program that comes with Windows, whatever else is in the PATH
pub fn system_program(name: &str) -> PathBuf {
    let root = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&root).join("System32").join(name)
}

/// Lets a program outlive this one: Ctrl+C and closing the terminal do not reach it.
pub fn detach(command: &mut Command) -> &mut Command {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
    }
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) -> io::Result<()> {
    let (program, arguments) = imp::URL_OPENER;
    Command::new(program)
        .args(arguments)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}
