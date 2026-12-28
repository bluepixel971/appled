"use client";

import { type KeyboardEvent, useEffect, useRef, useState } from "react";

type Example = { name: string; command: string; head: string[]; rows: string[][]; note?: string };

// Made-up devices with real versions
const EXAMPLES: Example[] = [
  {
    name: "Find devices",
    command: "appled scan",
    head: ["CONNECTION", "NAME", "MODEL", "OS"],
    rows: [
      ["USB", "Alex's iPhone", "iPhone 16", "iOS 27.3.1"],
      ["Wi-Fi", "Living Room", "Apple TV 4K (3rd generation)", "tvOS 26.5"],
      ["Wi-Fi", "Kitchen", "HomePod mini", "audioOS 27.2.1"],
    ],
    note: "Watching USB and Wi-Fi. Press Ctrl+C to quit.",
  },
  {
    name: "Check updates",
    command: 'appled updates "iPhone 16e" --type ipsw',
    head: ["VERSION", "BUILD", "RELEASED", "SIGNED", "MAX SIZE"],
    rows: [
      ["27.3.1", "24C101", "2026-12-21", "yes", "12.30 GB"],
      ["27.3", "24C69", "2026-12-14", "yes", "12.30 GB"],
      ["27.2.1", "24B156", "2026-11-09", "no", "12.10 GB"],
      ["27.2", "24B119", "2026-10-26", "no", "12.10 GB"],
    ],
  },
  {
    name: "Reach iCloud devices",
    command: "appled icloud devices",
    head: ["NAME", "MODEL", "STATUS", "BATTERY"],
    rows: [
      ["Alex's iPhone", "iPhone 16", "online", "81% charging"],
      ["Work iPad", "iPad Pro", "online", "46%"],
      ["Old MacBook", "MacBook Pro", "offline", "-"],
    ],
  },
];

const TONE: Record<string, string> = {
  yes: "good",
  online: "good",
  no: "bad",
  offline: "bad",
};

export function Terminal() {
  const [active, setActive] = useState(0);
  const [typed, setTyped] = useState(EXAMPLES[0].command.length);
  const tabs = useRef<(HTMLButtonElement | null)[]>([]);
  const example = EXAMPLES[active];
  const done = typed >= example.command.length;

  useEffect(() => {
    if (done) return;
    const timer = setTimeout(() => setTyped(typed + 1), 28);
    return () => clearTimeout(timer);
  }, [typed, done]);

  function open(index: number) {
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    setActive(index);
    setTyped(still ? EXAMPLES[index].command.length : 0);
  }

  function onKeyDown(event: KeyboardEvent) {
    const by = { ArrowRight: 1, ArrowLeft: EXAMPLES.length - 1 }[event.key];
    if (by === undefined) return;
    const next = (active + by) % EXAMPLES.length;
    open(next);
    tabs.current[next]?.focus();
    event.preventDefault();
  }

  return (
    <div className="terminal">
      <div className="terminal-tabs" role="tablist" aria-label="Examples" onKeyDown={onKeyDown}>
        {EXAMPLES.map((item, index) => (
          <button
            key={item.name}
            ref={(element) => {
              tabs.current[index] = element;
            }}
            type="button"
            role="tab"
            id={`example-${index}`}
            aria-selected={index === active}
            aria-controls="terminal"
            tabIndex={index === active ? 0 : -1}
            onClick={() => open(index)}
          >
            {item.name}
          </button>
        ))}
      </div>
      <div
        className="terminal-body"
        role="tabpanel"
        id="terminal"
        aria-labelledby={`example-${active}`}
        tabIndex={0}
      >
        <p className="line">
          <span className="prompt">$</span> {example.command.slice(0, typed)}
          {!done && <span className="cursor" />}
        </p>
        <div className={done ? "output shown" : "output"}>
          <table>
            <thead>
              <tr>
                {example.head.map((cell) => (
                  <th key={cell} scope="col">
                    {cell}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {example.rows.map((row) => (
                <tr key={row.join()}>
                  {row.map((cell, column) => (
                    <td key={example.head[column]} className={TONE[cell]}>
                      {cell}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
          {example.note && <p className="note">{example.note}</p>}
        </div>
      </div>
    </div>
  );
}
