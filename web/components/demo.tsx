"use client";

import { type KeyboardEvent, useEffect, useRef, useState } from "react";

type Screen = {
  tab: string;
  title: string;
  header: string[];
  rows: string[][];
  help: string;
};

// Made-up devices; the versions are real.
const SCREENS: Screen[] = [
  {
    tab: "SCAN",
    title: "devices in range",
    header: ["CONNECTION", "NAME", "MODEL", "OS"],
    rows: [
      ["USB", "Alex's iPhone", "iPhone 16", "iOS 27.3.1"],
      ["Wi-Fi", "Living Room", "Apple TV 4K (3rd generation)", "tvOS 26.5"],
      ["Wi-Fi", "Kitchen", "HomePod mini", "audioOS 27.2.1"],
    ],
    help: "updates by itself when a device comes or goes",
  },
  {
    tab: "ICLOUD",
    title: "find my",
    header: ["NAME", "MODEL", "STATUS", "BATTERY"],
    rows: [
      ["Alex's iPhone", "iPhone 16", "online", "81% charging"],
      ["Work iPad", "iPad Pro", "online", "46%"],
      ["Old MacBook", "MacBook Pro", "offline", "-"],
    ],
    help: "play a sound, show a message, turn on lost mode",
  },
  {
    tab: "UPDATES",
    title: "iPhone 16e / iPhone17,5",
    header: ["VERSION", "BUILD", "RELEASED", "SIGNED", "SIZE"],
    rows: [
      ["27.3.1", "24C101", "2026-12-21", "yes", "12.30 GB"],
      ["27.3", "24C69", "2026-12-14", "yes", "12.30 GB"],
      ["27.2.1", "24B156", "2026-11-09", "no", "12.10 GB"],
      ["27.2", "24B119", "2026-10-26", "no", "12.10 GB"],
    ],
    help: "every version ipsw.me knows, for 296 device models",
  },
  {
    tab: "INSTALL",
    title: "apple software for windows",
    header: ["SOFTWARE", "VERSION", "ABOUT"],
    rows: [
      ["Apple driver", "latest", "USB driver and device service only"],
      ["Apple Devices", "store", "manage, back up and restore"],
      ["iCloud", "store", "iCloud for Windows"],
      ["iTunes", "10.5.3 to latest", "pick any of 57 versions"],
    ],
    help: "only runs installers with a valid Apple signature",
  },
];

export function Demo() {
  const [active, setActive] = useState(0);
  const [selected, setSelected] = useState(0);
  const tabs = useRef<(HTMLButtonElement | null)[]>([]);
  const focusTab = useRef(false);
  const screen = SCREENS[active];

  useEffect(() => {
    if (focusTab.current) {
      tabs.current[active]?.focus();
      focusTab.current = false;
    }
  }, [active]);

  function open(index: number) {
    setActive(index);
    setSelected(0);
  }

  function onKeyDown(event: KeyboardEvent) {
    const last = screen.rows.length - 1;
    const digit = Number(event.key);
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      const by = event.key === "ArrowRight" ? 1 : SCREENS.length - 1;
      focusTab.current = true;
      open((active + by) % SCREENS.length);
    } else if (event.key === "ArrowDown") {
      setSelected(Math.min(selected + 1, last));
    } else if (event.key === "ArrowUp") {
      setSelected(Math.max(selected - 1, 0));
    } else if (digit >= 1 && digit <= SCREENS.length) {
      focusTab.current = true;
      open(digit - 1);
    } else {
      return;
    }
    event.preventDefault();
  }

  return (
    <div className="demo" onKeyDown={onKeyDown}>
      <div className="tabs" role="tablist" aria-label="Screens of appled">
        {SCREENS.map((item, index) => (
          <button
            key={item.tab}
            ref={(element) => {
              tabs.current[index] = element;
            }}
            type="button"
            role="tab"
            id={`tab-${index}`}
            aria-selected={index === active}
            aria-controls="screen"
            tabIndex={index === active ? 0 : -1}
            onClick={() => open(index)}
          >
            {index + 1}:{item.tab}
          </button>
        ))}
      </div>
      <div className="screen" role="tabpanel" id="screen" aria-labelledby={`tab-${active}`}>
        <p className="screen-title">{screen.title}</p>
        <div className="scroll">
          <table>
            <thead>
              <tr>
                {screen.header.map((cell) => (
                  <th key={cell} scope="col">
                    {cell}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {screen.rows.map((row, index) => (
                <tr
                  key={row.join()}
                  className={index === selected ? "selected" : undefined}
                  onMouseEnter={() => setSelected(index)}
                >
                  {row.map((cell, column) => (
                    <td
                      key={screen.header[column]}
                      className={cell === "no" || cell === "offline" ? "bad" : undefined}
                    >
                      {cell}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
      <p className="screen-help">{screen.help}</p>
    </div>
  );
}
