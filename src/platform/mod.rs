//! OS-specific code. Each module exposes the same items; only the one for the
//! target OS is compiled.

use std::{
    io,
    path::PathBuf,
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
