"use client";

import { useState } from "react";
import { CHIPS, isTooOld, isVersion, toolsFor } from "../lib/jailbreak";

export function Checker() {
  const [chip, setChip] = useState("a12");
  const [text, setText] = useState("");
  const version = text.trim();

  return (
    <div className="checker">
      <div className="fields">
        <label>
          Device
          <select value={chip} onChange={(event) => setChip(event.target.value)}>
            {CHIPS.map((item) => (
              <option key={item.id} value={item.id}>
                {item.chip}: {item.devices}
              </option>
            ))}
          </select>
        </label>
        <label>
          iOS or iPadOS version
          <input
            value={text}
            onChange={(event) => setText(event.target.value)}
            inputMode="decimal"
            autoComplete="off"
            placeholder="17.3.1"
          />
        </label>
      </div>
      <p className="answer" aria-live="polite">
        <Answer chip={chip} version={version} />
      </p>
    </div>
  );
}

function Answer({ chip, version }: { chip: string; version: string }) {
  if (!version) return "Enter the version from Settings > General > About.";
  if (!isVersion(version)) return "Enter only the version number, such as 17.3.1.";
  const tools = toolsFor(chip, version);
  if (tools.length > 0) {
    return (
      <>
        Supported by{" "}
        {tools.map((tool, index) => (
          <span key={tool.name}>
            {index > 0 && " and "}
            <a href={tool.site}>{tool.name}</a>
          </span>
        ))}
        .
      </>
    );
  }
  if (isTooOld(chip, version)) {
    return (
      <>
        Too old for the tools on this page. Look it up in the{" "}
        <a href="https://ios.cfw.guide/get-started/">iOS CFW Guide</a>.
      </>
    );
  }
  return `None of these tools supports ${version} on this device.`;
}
