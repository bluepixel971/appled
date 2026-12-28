// Version ranges as published by the projects themselves, checked on CHECKED.
export const CHECKED = "28 December 2026";

export type Tool = { name: string; site: string; guide: string; kind: string; about: string };

export const TOOLS = {
  dopamine: {
    name: "Dopamine",
    site: "https://ellekit.space/dopamine/",
    guide: "https://ios.cfw.guide/installing-dopamine/",
    kind: "Semi-untethered",
    about:
      "An app on the device. After a restart, open it to jailbreak again. No computer needed for that, though the app may have to be re-signed from time to time.",
  },
  palera1n: {
    name: "palera1n",
    site: "https://palera.in/",
    guide: "https://ios.cfw.guide/installing-palera1n/",
    kind: "Semi-tethered",
    about:
      "Runs from a Mac or Linux computer over USB. After a restart, the device works normally, and needs the computer to jailbreak again. On an iPhone 8 or X, the passcode, Face ID and Apple Pay must stay off while jailbroken.",
  },
  checkra1n: {
    name: "checkra1n",
    site: "https://checkra.in/",
    guide: "https://checkra.in/",
    kind: "Semi-tethered",
    about:
      "The older counterpart of palera1n, for iOS 12 to 14. Also needs a Mac or Linux computer. Its iOS 14 support is marked as preliminary.",
  },
} satisfies Record<string, Tool>;

type ToolId = keyof typeof TOOLS;
type Range = { from: string; to: string; tools: ToolId[] };

/** `to` is the last version that works. */
export const CHIPS: { id: string; chip: string; devices: string; ranges: Range[] }[] = [
  {
    id: "a8",
    chip: "A8 to A11",
    devices: "iPhone 6s to iPhone X, iPad 5 to 7",
    ranges: [
      { from: "12.0", to: "14.8.1", tools: ["checkra1n"] },
      { from: "15.0", to: "18.7.1", tools: ["dopamine", "palera1n"] },
      { from: "18.7.2", to: "18.99", tools: ["palera1n"] },
    ],
  },
  {
    id: "a12",
    chip: "A12 and A13",
    devices: "iPhone XR, XS, 11 and SE (2nd generation), iPad 8 and 9",
    ranges: [
      { from: "15.0", to: "18.7.1", tools: ["dopamine"] },
      { from: "26.0", to: "26.0.1", tools: ["dopamine"] },
    ],
  },
  {
    id: "a14",
    chip: "A14 to A17, M1 and M2",
    devices: "iPhone 12 to 15, iPhone SE (3rd generation), iPad 10, iPad Pro and Air with M1 or M2",
    ranges: [{ from: "15.0", to: "17.3.1", tools: ["dopamine"] }],
  },
  {
    id: "a18",
    chip: "A18, M3 and newer",
    devices: "iPhone 16 and later, iPad with M3 or later",
    ranges: [],
  },
];

function compare(a: string, b: string): number {
  const [left, right] = [a, b].map((version) => version.split(".").map(Number));
  for (let i = 0; i < 3; i++) {
    const by = (left[i] ?? 0) - (right[i] ?? 0);
    if (by !== 0) return by;
  }
  return 0;
}

export const isVersion = (text: string) => /^\d{1,2}(\.\d{1,2}){0,2}$/.test(text);

export function toolsFor(chipId: string, version: string): Tool[] {
  const ranges = CHIPS.find((chip) => chip.id === chipId)?.ranges ?? [];
  return ranges
    .filter((range) => compare(version, range.from) >= 0 && compare(version, range.to) <= 0)
    .flatMap((range) => range.tools.map((tool) => TOOLS[tool]));
}

/** Older versions had other tools, which this page does not cover. */
export const isTooOld = (chipId: string, version: string) =>
  compare(version, chipId === "a8" ? "12.0" : "15.0") < 0;
