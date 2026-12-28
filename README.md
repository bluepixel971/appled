# appled

The command line for Apple devices, on Windows, macOS and Linux.

- **Find devices** on USB and Wi-Fi, live, as they come and go
- **Look up every software update** for a device, and whether Apple still signs it
- **Reach your iCloud devices**: battery, location, play a sound, show a message, lost mode
- **Install and remove Apple's Windows software**: only the driver, or any iTunes version
- **See what can be jailbroken**, and with which of 120 tools
- **Get notified** when devices come and go or Apple releases something

[Website](https://bluepixel971.github.io/appled/) · [Docs](https://bluepixel971.github.io/appled/docs) · [MCP](https://bluepixel971.github.io/appled/mcp) · [Releases](https://github.com/bluepixel971/appled/releases)

```console
$ appled scan --once
CONNECTION  NAME           JAILBREAK    MODEL                         OS              MODE    SERIAL / ADDRESS
USB         Alex's iPhone  available    iPhone 11                     iOS 18.7.1      normal  00008030000A11112222801C
Wi-Fi       Living Room    unavailable  Apple TV 4K (3rd generation)  tvOS 26.5       normal  192.168.1.20
Wi-Fi       Kitchen        unavailable  HomePod mini                  audioOS 27.2.1  normal  192.168.1.21
```

## Install

appled is a single file.

**Windows** (64-bit, in PowerShell)

```powershell
curl.exe -fL -o appled.exe https://github.com/bluepixel971/appled/releases/latest/download/appled-windows-x64.exe
.\appled.exe
```

**macOS** (Apple silicon)

```sh
curl -fL -o appled https://github.com/bluepixel971/appled/releases/latest/download/appled-macos-arm64
chmod +x appled
./appled
```

**Linux** (64-bit x86)

```sh
curl -fL -o appled https://github.com/bluepixel971/appled/releases/latest/download/appled-linux-x64
chmod +x appled
./appled
```

To run it from any folder, move the file to one that is in your `PATH`. From then on, appled keeps itself up to date; `appled settings auto-update off` stops that.

## Use

Run `appled` on its own for the full-screen interface, which works with keys and mouse, or use the commands:

| Command | What it does |
| --- | --- |
| `appled scan` | Watch for devices on USB and Wi-Fi |
| `appled updates "iPhone 16" --signed` | List the updates Apple still lets you install |
| `appled identify A2483` | Find the model for an A number |
| `appled devices pro --only ipad` | List device models |
| `appled releases --only ipados` | List what Apple released recently |
| `appled install driver` | Install only Apple's USB driver (Windows) |
| `appled uninstall` | List installed Apple software, to remove it (Windows) |
| `appled notify` | Show desktop notifications for devices and releases |
| `appled settings` | Show or change the settings |
| `appled icloud auth login` | Sign in to iCloud; repeat for more accounts |
| `appled icloud auth register` | Open Apple's page to create an account |
| `appled icloud devices` | List your iCloud devices |
| `appled icloud sound "My iPhone"` | Play a sound on a device |
| `appled mcp` | Let AI apps such as Claude [use appled](https://bluepixel971.github.io/appled/mcp) |

`--only` filters by device (`iphone`, `appletv`, `homepod`...) or system (`ios`, `tvos`...). `--json` gives output for scripts. Every command has `--help`, and the [docs](https://bluepixel971.github.io/appled/docs) list all options.

## Your Apple Account

Your password is neither saved nor sent; Apple receives proof that you know it. The sign-in itself is saved on your computer until you run `appled icloud auth disconnect`. Do not share that file.

Apple has no official interface for iCloud devices. appled uses the same requests as icloud.com, so Apple can change or block this at any time.

## Build it yourself

With a current stable [Rust](https://rustup.rs):

```sh
git clone https://github.com/bluepixel971/appled
cd appled
cargo build --release
```

The program is then in `target/release`. An optimized build also updates itself; `cargo build` without `--release` never does on its own. [CONTRIBUTING.md](CONTRIBUTING.md) explains the code.

The website is a Next.js app in [`web`](web); run `npm install` and `npm run dev` there.

## Credits

Update data comes from [ipsw.me](https://ipsw.me), jailbreak data from [AppleDB](https://appledb.dev). The sign-in to iCloud builds on what [pyicloud](https://github.com/timlaing/pyicloud) and [icloudpd](https://github.com/icloud-photos-downloader/icloud_photos_downloader) found out. appled is not affiliated with Apple.
