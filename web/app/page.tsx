import type { ReactNode } from "react";
import Link from "next/link";
import { Install } from "../components/install";
import { Terminal } from "../components/terminal";

function Feature({ title, text, children }: { title: string; text: string; children: ReactNode }) {
  return (
    <div className="feature">
      <div>
        <h3>{title}</h3>
        <p>{text}</p>
      </div>
      <pre className="shell">{children}</pre>
    </div>
  );
}

const Command = ({ children }: { children: ReactNode }) => (
  <>
    <span className="prompt">$</span> <b>{children}</b>
    {"\n"}
  </>
);

export default function Page() {
  return (
    <main>
      <section className="hero wrap">
        <h1>The command line for Apple devices</h1>
        <div className="hero-side">
          <p>
            See what is plugged in or on your Wi-Fi, look up any software update, and reach your
            iCloud devices. On Windows, macOS and Linux.
          </p>
          <p className="actions">
            <a className="button" href="#install">
              Install appled
            </a>
            <Link href="/docs">Read the docs</Link>
          </p>
        </div>
        <Terminal />
      </section>

      <section className="features wrap">
        <Feature
          title="Devices show up as you plug them in"
          text="Leave a scan running while you work. It names each device and its system, over USB and Wi-Fi, even in recovery mode."
        >
          <Command>appled scan --only iphone,ipad</Command>
          <span className="good">+ connected</span>
          {"     Work iPad (iPad Air) on USB\n"}
          <span className="bad">- disconnected</span>
          {"  Alex's iPhone (iPhone 16) on USB"}
        </Feature>
        <Feature
          title="The Windows driver, without iTunes"
          text="Windows needs Apple's driver to talk to an iPhone. appled takes just that part from Apple's installer, and checks Apple's signature before it runs."
        >
          <Command>appled install driver</Command>
          {"[##############################] 100%  202 / 202 MB\nExtracting the driver...\n"}
          {"Installed Apple's device driver"}
        </Feature>
        <Feature
          title="Ready for your scripts"
          text="Add --json to any list and pass it on. Exit codes tell you whether it worked."
        >
          <Command>{"appled updates A2483 --signed --json \\\n    | jq -r '.ipsw[0].version'"}</Command>
          {"27.3.1"}
        </Feature>
      </section>

      <section id="install" className="get">
        <div className="wrap">
          <h2>Install</h2>
          <p>One file with nothing else to set up. It updates itself with appled update.</p>
          <Install />
        </div>
      </section>
    </main>
  );
}
