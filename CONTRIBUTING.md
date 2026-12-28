# Working on appled

```sh
cargo test
cargo fmt
cargo clippy --all-targets -- -D warnings
```

GitHub runs the same on every push, on Windows, macOS and Linux.

## Where things are

| Path | What it holds |
| --- | --- |
| `src/lib.rs` | The library: everything that knows Apple, and nothing about the terminal |
| `src/ipsw/` | Client for ipsw.me |
| `src/detect/` | Devices on USB and Wi-Fi, and through Windows when in WSL |
| `src/icloud/` | Signing in to iCloud, and Find My |
| `src/family.rs`, `src/jailbreak.rs` | Kinds of devices; which jailbreak works on what |
| `src/main.rs` | The program, made of the modules below |
| `src/cli/` | The arguments, and one module per group of commands |
| `src/tui/` | The full-screen interface |
| `src/catalog.rs`, `devices.rs`, `filter.rs` | Lookups that the commands, the interface and the MCP server share |
| `src/software/` | Installing and removing Apple's Windows software |
| `src/notify.rs`, `settings.rs`, `update.rs`, `output.rs` | Desktop notifications, settings, self-update, tables and questions |
| `src/platform/` | What differs between systems |
| `web/` | The website |

In `src/tui`, `app.rs` holds the state, `keys.rs`, `mouse.rs` and `sign_in.rs` change it, `lists.rs` fills the lists, `view.rs` draws, and `work.rs` does slow things in threads that report back with a `Message`.

## Rules

- Text from devices, networks and services goes through `output::printable` before it reaches the terminal.
- Values reach PowerShell and AppleScript as arguments or environment variables, never inside the script.
- Whatever is downloaded and run has its signature or checksum checked first.
- Passwords and codes are never saved or logged.

## Renew the jailbreak data

```sh
python3 scripts/update-jailbreaks.py
```

## Release

Set the version in `Cargo.toml`, commit, then push a tag with the same version, such as `v0.2.0`.
