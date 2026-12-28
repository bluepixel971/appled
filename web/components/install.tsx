"use client";

import { useEffect, useState } from "react";
import { SYSTEMS } from "../lib/site";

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
      <div className="install-top">
        <div className="switch" role="group" aria-label="Your system">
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
        <button
          type="button"
          className="copy"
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
      <pre>
        <code>{system.command}</code>
      </pre>
      <p className="needs">{system.needs}</p>
    </div>
  );
}
