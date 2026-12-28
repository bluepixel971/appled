//! Runs installers and other Windows programs, and checks who signed them.

use std::path::Path;

use crate::{Result, platform};

pub const CANCELLED: i32 = 1602;
pub const RESTART_NEEDED: i32 = 3010;

/// Fails unless the file has a valid signature by Apple.
pub fn verify(file: &Path) -> Result<()> {
    if !cfg!(windows) {
        eprintln!("warning: signatures can only be checked on Windows");
        return Ok(());
    }
    let output = platform::powershell(
        "$s = Get-AuthenticodeSignature -LiteralPath $env:APPLED_FILE; \
         $s.Status; $s.SignerCertificate.Subject",
    )
    .env("APPLED_FILE", file)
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
pub fn start(file: &Path) -> Result<i32> {
    if file.extension().is_some_and(|extension| extension == "msi") {
        let file = format!("\"{}\"", file.display());
        return administrator("msiexec.exe", &["/i", &file, "/passive", "/norestart"]);
    }
    // It asks for administrator rights by itself.
    let script = format!(
        "$ErrorActionPreference = 'Stop'; try {{ \
         $p = Start-Process -FilePath $env:APPLED_FILE -Wait -PassThru; exit $p.ExitCode \
         }} catch {{ exit {CANCELLED} }}"
    );
    let status = platform::powershell(&script)
        .env("APPLED_FILE", file)
        .status()?;
    Ok(status.code().unwrap_or(-1))
}

/// Runs a program of Windows as administrator and returns its exit code.
pub fn administrator(program: &str, arguments: &[&str]) -> Result<i32> {
    let script = format!(
        "$ErrorActionPreference = 'Stop'; try {{ \
         $p = Start-Process $env:APPLED_PROGRAM -Verb RunAs -Wait -PassThru \
         -ArgumentList $env:APPLED_ARGUMENTS; exit $p.ExitCode \
         }} catch {{ exit {CANCELLED} }}"
    );
    let status = platform::powershell(&script)
        .env("APPLED_PROGRAM", platform::system_program(program))
        .env("APPLED_ARGUMENTS", arguments.join(" "))
        .status()?;
    Ok(status.code().unwrap_or(-1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_a_valid_signature_by_apple() {
        let subject = "CN=Apple Inc., O=Apple Inc., L=Cupertino, S=California, C=US";
        assert!(is_signed_by_apple(&format!("Valid\r\n{subject}\r\n")));
        assert!(!is_signed_by_apple(&format!(
            "HashMismatch\r\n{subject}\r\n"
        )));
        assert!(!is_signed_by_apple("Valid\r\nCN=Apple Inc., O=Someone\r\n"));
        assert!(!is_signed_by_apple(""));
    }
}
