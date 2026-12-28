use std::process::{Command, Output};

fn appled(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_appled"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn info_reports_the_current_platform() {
    let out = appled(&["info"]);
    assert!(out.status.success());

    let expected = if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains(expected), "{stdout}");
}

#[test]
fn unknown_command_fails() {
    assert!(!appled(&["nope"]).status.success());
}
