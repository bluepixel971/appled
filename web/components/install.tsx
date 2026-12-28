"use client";

import { useEffect, useState } from "react";

const DOWNLOAD = "https://github.com/bluepixel971/appled/releases/latest/download";

const unix = (file: string) =>
  `curl -fL -o appled ${DOWNLOAD}/${file}\nchmod +x appled\n./appled`;

const SYSTEMS = [
  {
    name: "Windows",
    needs: "64-bit Windows, in PowerShell",
    command: `curl.exe -fL -o appled.exe ${DOWNLOAD}/appled-windows-x64.exe\n.\\appled.exe`,
  },
  { name: "macOS", needs: "Mac with Apple silicon", command: unix("appled-macos-arm64") },
  { name: "Linux", needs: "64-bit x86", command: unix("appled-linux-x64") },
];

export function Install() {
  const [active, setActive] = useState(0);
  const [copied, setCopied] = useState(false);
  const system = SYSTEMS[active];

  useEffect(() => {
    const agent = navigator.userAgent;
    if (/Mac/.test(agent)) setActive(1);
    else if (/Linux/.test(agent) && !/Android/.test(agent)) setActive(2);
  }, []);

  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);

  return (
    <div className="install">
      <div className="choices" role="group" aria-label="Your system">
        {SYSTEMS.map((item, index) => (
          <button
            key={item.name}
            type="button"
            aria-pressed={index === active}
            onClick={() => {
              setActive(index);
              setCopied(false);
            }}
          >
            {item.name}
          </button>
        ))}
      </div>
      <pre>
        <code>{system.command}</code>
      </pre>
      <div className="install-foot">
        <span>{system.needs}</span>
        <button
          type="button"
          onClick={() =>
            navigator.clipboard.writeText(system.command).then(
              () => setCopied(true),
              () => setCopied(false),
            )
          }
        >
          <span aria-live="polite">{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
    </div>
  );
}
