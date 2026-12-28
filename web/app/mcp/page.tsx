import type { Metadata } from "next";
import Link from "next/link";

export const metadata: Metadata = {
  title: "MCP",
  description: "Connect appled to Claude and other AI apps with the Model Context Protocol.",
};

const SECTIONS = [
  ["connect", "Connect it"],
  ["ask", "What to ask"],
  ["tools", "Tools"],
  ["privacy", "What the AI can see"],
  ["problems", "Solve problems"],
];

const TOOLS = [
  ["scan_devices", "Find Apple devices on USB and Wi-Fi, with model and system version"],
  ["list_models", "Search the device models"],
  ["identify_model", "Name a device from its A number"],
  ["device_updates", "List updates for a device, and whether Apple still signs them"],
  ["recent_releases", "List what Apple released recently"],
];

const CONFIG = `{
  "mcpServers": {
    "appled": {
      "command": "C:\\\\Tools\\\\appled.exe",
      "args": ["mcp"]
    }
  }
}`;

export default function Mcp() {
  return (
    <div className="docs wrap">
      <nav aria-label="On this page">
        <ul>
          {SECTIONS.map(([id, title]) => (
            <li key={id}>
              <a href={`#${id}`}>{title}</a>
            </li>
          ))}
        </ul>
      </nav>
      <main>
        <h1>MCP</h1>
        <p className="lead">
          Let Claude and other AI apps use appled to find your Apple devices and look up software
          updates. It speaks the <a href="https://modelcontextprotocol.io">Model Context Protocol</a>
          , runs on your computer and can only read.
        </p>

        <section id="connect">
          <h2>Connect it</h2>
          <p>
            You need appled 0.1.1 or later; <code>appled --version</code> shows yours. The app starts{" "}
            <code>appled mcp</code> by itself, so there is nothing to keep running.
          </p>
          <div className="entry">
            <h3>Claude Code</h3>
            <p>With appled in your PATH, run this once:</p>
            <pre className="shell">
              <span className="prompt">$</span> claude mcp add --scope user appled -- appled mcp
            </pre>
            <p>
              Otherwise, write the full path to the file in place of the second <code>appled</code>.
            </p>
          </div>
          <div className="entry">
            <h3>Claude Desktop and other apps</h3>
            <p>
              Add appled to the app&apos;s MCP configuration, with the full path to the file, and
              restart the app. In Claude Desktop, open it from Settings &gt; Developer &gt; Edit
              Config.
            </p>
            <pre className="shell">{CONFIG}</pre>
            <p>
              On macOS and Linux, the path looks like <code>/usr/local/bin/appled</code>.
            </p>
          </div>
        </section>

        <section id="ask">
          <h2>What to ask</h2>
          <ul className="points">
            <li>Which Apple devices are on my network, and are they up to date?</li>
            <li>Can I still install iOS 26 on an iPhone 13 Pro?</li>
            <li>Which iPad is A2270?</li>
            <li>What did Apple release this week for iPad?</li>
          </ul>
        </section>

        <section id="tools">
          <h2>Tools</h2>
          <table className="rows">
            <tbody>
              {TOOLS.map(([name, about]) => (
                <tr key={name}>
                  <th scope="row">
                    <code>{name}</code>
                  </th>
                  <td>{about}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>

        <section id="privacy">
          <h2>What the AI can see</h2>
          <p>
            A scan gives the AI app the names, models and system versions of the devices it finds.
            Names can contain people&apos;s names. Serial numbers and network addresses are left out.
          </p>
          <p>
            Your iCloud accounts are not available over MCP: no locations, no sounds, no lost mode.
            No tool changes or installs anything.
          </p>
        </section>

        <section id="problems">
          <h2>Solve problems</h2>
          <p>
            If the app says that the server failed to start, check the path, and that{" "}
            <code>appled --version</code> says 0.1.1 or later. If USB devices are missing in WSL, use
            the Windows version of appled: WSL cannot reach USB, but it can start{" "}
            <code>appled.exe</code>.
          </p>
          <p>
            For the commands themselves, see the <Link href="/docs">docs</Link>.
          </p>
        </section>
      </main>
    </div>
  );
}
