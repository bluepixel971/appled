//! Runs installers and other Windows programs, and checks who signed them.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

use crate::Result;

pub const CANCELLED: i32 = 1602;

/// Fails unless the file has a valid signature by Apple.
pub fn verify(file: &Path) -> Result<()> {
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
pub fn start(file: &Path) -> Result<i32> {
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
pub fn powershell(script: &str, file: &Path) -> Command {
    let mut command = Command::new(system_program(r"WindowsPowerShell\v1.0\powershell.exe"));
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("APPLED_FILE", file)
        // Set by PowerShell 7, and keeps this older one from finding its modules
        .env_remove("PSModulePath");
    command
}

pub fn system_program(name: &str) -> PathBuf {
    let root = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&root).join("System32").join(name)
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
