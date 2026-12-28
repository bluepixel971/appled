#!/usr/bin/env python3
"""Rebuilds data/jailbreaks.json from AppleDB (https://appledb.dev, MIT license).

AppleDB lists builds. This turns them into ranges of released versions, as people
know the version of their device, and groups the devices that have the same ranges.
"""

import json
import re
import urllib.request
from collections import defaultdict
from datetime import date
from pathlib import Path

API = "https://api.appledb.dev"
DEVICES = re.compile(r"(iPhone|iPad|iPod|AppleTV|Watch|AudioAccessory)\d+,\d+$")
SYSTEMS = {
    "iPhone OS", "iPhone Software", "iOS", "iPadOS", "Apple TV Software", "tvOS", "watchOS",
    "HomePod Software", "audioOS",
}
# Built on a flaw in the chip that no update can fix, so later versions work as well.
OPEN_ENDED = {"palera1n"}


def fetch(path):
    request = urllib.request.Request(f"{API}/{path}", headers={"User-Agent": "appled-data"})
    with urllib.request.urlopen(request, timeout=120) as response:
        return json.load(response)


def key(version):
    numbers = [int(part) for part in version.split(".")]
    return tuple(numbers + [0] * (4 - len(numbers)))


def ranges(supported, released):
    """Runs of released versions without an unsupported one in between"""
    runs, open_run = [], False
    for version in sorted(released, key=key):
        if version not in supported:
            open_run = False
        elif open_run:
            runs[-1][1] = version
        else:
            runs.append([version, version])
            open_run = True
    return runs


def main():
    version_of = defaultdict(dict)  # device -> build -> version
    for firmware in fetch("ios/main.json"):
        version = firmware["version"]
        if (
            firmware["osStr"] in SYSTEMS
            and re.fullmatch(r"\d+(\.\d+){0,3}", version)
            and not firmware.get("beta")
            and not firmware.get("rc")
        ):
            for device in firmware.get("deviceMap") or []:
                version_of[device][firmware.get("build")] = version

    tools = []
    for jailbreak in fetch("jailbreak/main.json"):
        info = jailbreak.get("info") or {}
        supported = defaultdict(set)
        for entry in jailbreak.get("compatibility") or []:
            for device in filter(DEVICES.match, entry["devices"]):
                builds = version_of[device]
                supported[device] |= {builds[b] for b in entry["firmwares"] if b in builds}
        groups = defaultdict(list)
        for device, versions in supported.items():
            runs = ranges(versions, set(version_of[device].values()))
            if runs and jailbreak["name"] in OPEN_ENDED:
                runs = [[runs[0][0], None]]
            if runs:
                groups[json.dumps(runs)].append(device)
        if not groups:
            continue
        site = info.get("website") or info.get("wiki") or {}
        site = site[0] if isinstance(site, list) else site
        url = site.get("url", "")
        tools.append({
            "name": jailbreak["name"],
            "site": url if re.match(r"https?://", url) else "https://appledb.dev",
            "kind": (info.get("type") or "unknown").lower(),
            "support": [
                {"devices": sorted(devices), "versions": json.loads(runs)}
                for runs, devices in sorted(groups.items())
            ],
        })

    # The one for the newest version first, then the one for the most devices
    def rank(tool):
        ends = [run[1] or "999" for group in tool["support"] for run in group["versions"]]
        count = sum(len(group["devices"]) for group in tool["support"])
        return max(map(key, ends)), count

    tools.sort(key=lambda tool: tool["name"].lower())
    tools.sort(key=rank, reverse=True)
    target = Path(__file__).resolve().parent.parent / "data" / "jailbreaks.json"
    lines = ",\n".join(json.dumps(tool, separators=(",", ":")) for tool in tools)
    target.write_text(f'{{"checked":"{date.today()}","tools":[\n{lines}\n]}}\n')
    devices = {d for tool in tools for group in tool["support"] for d in group["devices"]}
    print(f"{len(tools)} jailbreaks for {len(devices)} devices, {target.stat().st_size} bytes")


if __name__ == "__main__":
    main()
