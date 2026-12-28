//! The iTunes installer is a program with a cabinet archive attached, which holds
//! the installers of its parts.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use super::windows::system_program;
use crate::Result;

pub const DRIVER_FILE: &str = "AppleMobileDeviceSupport64.msi";

pub fn extract_driver(setup: &Path, folder: &Path) -> Result<PathBuf> {
    let bytes = fs::read(setup)?;
    let archive = find_cabinet(&bytes).ok_or("found no driver in the installer")?;
    let cabinet = folder.join("setup.cab");
    fs::write(&cabinet, archive)?;
    let status = Command::new(system_program("expand.exe"))
        .arg(&cabinet)
        .arg(format!("-F:{DRIVER_FILE}"))
        .arg(folder)
        .stdout(Stdio::null())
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

#[cfg(test)]
mod tests {
    use super::*;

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
