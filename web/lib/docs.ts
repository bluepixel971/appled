export type Entry = {
  usage: string;
  about: string;
  options?: [string, string][];
  examples?: string[];
};

export type Section = {
  id: string;
  title: string;
  intro?: string[];
  entries?: Entry[];
  table?: { head: [string, string]; rows: [string, string][] };
  after?: string[];
};

const ONLY: [string, string] = ["--only <kinds>", "Show only some devices or systems. See Filters."];

export const SECTIONS: Section[] = [
  {
    id: "interface",
    title: "Full-screen interface",
    intro: ["Run appled without a command to open it. It updates by itself while it is open."],
    table: {
      head: ["Key", "Action"],
      rows: [
        ["1 to 6, Tab", "Switch between Scan, iCloud, Updates, Releases, Jailbreak and Software"],
        ["← →", "Choose a category, such as iPhone or Mac"],
        ["↑ ↓", "Move through the list"],
        ["Enter", "Open or install what is selected"],
        ["/", "Search the device models (Updates)"],
        ["a, c", "Sign in, create an account (iCloud)"],
        ["s, x", "Play a sound, sign out (iCloud)"],
        ["x", "Remove what is selected (Software)"],
        ["n", "Turn desktop notifications on or off"],
        ["r", "Reload"],
        ["Esc, q", "Go back, quit"],
      ],
    },
    after: [
      "The mouse works as well: click tabs, categories and rows, click a row twice to open it, right-click to go back, and scroll. To select text, hold Shift while you drag.",
    ],
  },
  {
    id: "scan",
    title: "Find devices",
    intro: [
      "Lists Apple devices connected over USB and those announcing themselves on your network, such as Apple TV and HomePod. The list stays open and changes as devices come and go.",
    ],
    entries: [
      {
        usage: "appled scan",
        about: "Watch for devices until you press Ctrl+C.",
        options: [
          ["--once", "List the devices once and exit. Also happens with --json or in a pipe."],
          ["--time <seconds>", "With --once, how long to listen on the network. Default: 4."],
          ONLY,
        ],
        examples: ["appled scan --only iphone,ipad", "appled scan --once --json"],
      },
    ],
    after: [
      "iPhones in recovery and DFU mode are listed as well. Apple Watch and AirPods are not visible over USB or Wi-Fi.",
    ],
  },
  {
    id: "updates",
    title: "Look up models and updates",
    entries: [
      {
        usage: "appled updates <device>",
        about:
          "List every software update for a device. Give its name, its identifier or the A number printed on it.",
        options: [
          ["--type <all|ipsw|ota>", "Restore images, over-the-air updates or both."],
          ["--signed", "Only updates that Apple still lets you install."],
        ],
        examples: ['appled updates "iPhone 16" --signed', "appled updates A2483 --type ipsw"],
      },
      {
        usage: "appled identify <number>",
        about: "Find the model for an A number, from Settings > General > About > Model Number.",
        examples: ["appled identify A2483"],
      },
      {
        usage: "appled devices [search]",
        about: "List the known device models, and on which versions they can be jailbroken.",
        options: [ONLY],
        examples: ["appled devices pro --only ipad"],
      },
      {
        usage: "appled releases",
        about: "List what Apple released recently.",
        options: [["--days <number>", "How many release days to show. Default: 10."], ONLY],
        examples: ["appled releases --only ipados --days 30"],
      },
    ],
    after: [
      "The data comes from ipsw.me. It has no Apple Watch newer than Series 5, and its list of releases leaves out visionOS.",
    ],
  },
  {
    id: "filters",
    title: "Filters",
    intro: [
      "scan, devices, releases and icloud devices accept --only with one or more kinds, separated by commas.",
    ],
    table: {
      head: ["By", "Kinds"],
      rows: [
        ["Device", "iphone, ipad, ipod, mac, appletv, homepod, homeview, watch, vision, airport"],
        ["System", "ios, ipados, macos, tvos, audioos, watchos, visionos"],
      ],
    },
  },
  {
    id: "install-software",
    title: "Install and remove Apple software",
    intro: [
      "For Windows. iTunes and the driver are downloaded from Apple, and only run if their signature by Apple is valid. iCloud and Apple Devices come from the Microsoft Store.",
    ],
    entries: [
      {
        usage: "appled install <driver|itunes|icloud|apple-devices>",
        about: "driver installs only what Windows needs to talk to an iPhone or iPad, without iTunes.",
        options: [
          ["--list", "List the iTunes versions and pick one."],
          ["--version <version>", "Install this version of iTunes."],
          ["--download-only", "Save the installer in the current folder without running it."],
          ["--yes", "Do not ask for confirmation."],
        ],
        examples: ["appled install driver", "appled install itunes --version 12.9"],
      },
      {
        usage: "appled uninstall [driver|itunes|icloud|apple-devices|extras]",
        about:
          "Remove Apple software. Without a name, list what is installed. extras are the parts iTunes leaves behind, such as Bonjour.",
        options: [["--yes", "Do not ask for confirmation."]],
        examples: ["appled uninstall", "appled uninstall itunes"],
      },
    ],
    after: ["On Linux, install the usbmuxd package instead. macOS has everything built in."],
  },
  {
    id: "accounts",
    title: "iCloud accounts",
    intro: [
      "You can sign in to several Apple Accounts. Each becomes a numbered profile. Commands use the active one unless you add --profile with numbers, an account or all.",
    ],
    entries: [
      {
        usage: "appled icloud auth login",
        about:
          "Sign in. appled asks for your password and a verification code. Tap Allow on one of your devices to see the code, or type sms for a text message.",
      },
      {
        usage: "appled icloud auth register",
        about: "Open Apple's sign-up page, then continue with signing in here.",
        options: [["--sandbox", "Open the page for test accounts in App Store Connect."]],
      },
      { usage: "appled icloud auth status", about: "Check which profiles are still signed in." },
      { usage: "appled icloud auth profiles", about: "List the profiles." },
      { usage: "appled icloud auth use <profile>", about: "Choose the active profile." },
      {
        usage: "appled icloud auth refresh",
        about: "Renew the sign-in of all profiles, or of those you name.",
        examples: ["appled icloud auth refresh --profile 1,2"],
      },
      {
        usage: "appled icloud auth disconnect",
        about: "Sign out and delete the saved sign-in.",
      },
    ],
    after: [
      "Your password is neither saved nor sent; Apple receives proof that you know it. The saved sign-in gives access to your iCloud session, so do not share the file. appled info shows its folder.",
      "Apple has no official interface for this. appled uses the same requests as icloud.com, which Apple can change or block. Accounts with security keys and accounts from mainland China are not supported.",
    ],
  },
  {
    id: "icloud-devices",
    title: "iCloud devices",
    entries: [
      {
        usage: "appled icloud devices",
        about: "List your devices with battery and last known location.",
        options: [
          ["--locate", "Ask the devices where they are now."],
          ["--family", "Include devices of your family."],
          ONLY,
        ],
        examples: ["appled icloud devices --profile all --only iphone"],
      },
      { usage: "appled icloud sound <device>", about: "Play a sound." },
      {
        usage: "appled icloud message <device> <text>",
        about: "Show a message on the screen.",
        options: [["--sound", "Also play a sound."]],
      },
      {
        usage: "appled icloud lost <device> --phone <number>",
        about: "Lock a lost device and show a number to call. Asks for confirmation.",
        options: [
          ["--message <text>", "Text to show with the number."],
          ["--yes", "Do not ask for confirmation."],
        ],
      },
    ],
  },
  {
    id: "notifications",
    title: "Notifications",
    entries: [
      {
        usage: "appled notify",
        about:
          "Show a desktop notification when a device connects or disconnects and when Apple releases something, until you press Ctrl+C.",
        options: [["--test", "Only show an example."], ONLY],
        examples: ["appled notify --only iphone"],
      },
      {
        usage: "appled settings notifications <on|off>",
        about: "Also show the messages of the full-screen interface on the desktop.",
      },
    ],
    after: ["On Linux this needs notify-send, from the package libnotify-bin."],
  },
  {
    id: "scripts",
    title: "Use it in scripts",
    intro: [
      "Add --json to commands that list something. Errors go to the error output, and the exit code is 0 only on success.",
    ],
    entries: [
      {
        usage: `appled updates "iPhone 16" --signed --type ipsw --json | jq -r '.ipsw[0].url'`,
        about: "Get the download link of the newest restore image.",
      },
    ],
  },
  {
    id: "ai",
    title: "Use it with AI apps",
    entries: [
      {
        usage: "appled mcp",
        about:
          "Run as an MCP server for Claude and other AI apps, which start it themselves. The MCP page explains how to connect it.",
      },
    ],
  },
  {
    id: "keep-up",
    title: "Update appled",
    entries: [
      {
        usage: "appled update",
        about: "Replace appled with the latest release, after verifying its checksum.",
        options: [["--check", "Only tell whether there is a new version."]],
      },
      {
        usage: "appled settings auto-update <on|off>",
        about:
          "appled looks for a new version once a day when you use it, and installs it in the background. The next start uses it. This is on unless you turn it off.",
      },
    ],
    after: [
      "To remove appled, delete the file. Sign out first with appled icloud auth disconnect --profile all.",
    ],
  },
  {
    id: "problems",
    title: "Solve problems",
    table: {
      head: ["What you see", "What to do"],
      rows: [
        [
          "An iPhone is missing",
          "Unlock it, tap Trust, and use a cable that carries data. Some only charge.",
        ],
        [
          "No name or iOS version on Windows",
          "Unlock the iPhone. If it stays empty, run appled install driver and plug it in again.",
        ],
        [
          "No USB devices in WSL",
          "WSL has no access to USB. Put appled.exe, the Windows version, next to appled or in your PATH, and appled uses it to find devices.",
        ],
        [
          "Apple TV or HomePod is missing",
          "Use the same network, without a VPN, and allow appled in the firewall.",
        ],
        ["Not signed in to iCloud", "Run appled icloud auth login again."],
      ],
    },
  },
];
