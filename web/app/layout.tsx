import type { Metadata, Viewport } from "next";
import { Geist, Geist_Mono } from "next/font/google";
import Link from "next/link";
import type { ReactNode } from "react";
import { REPO } from "../lib/site";
import "./globals.css";

const sans = Geist({ subsets: ["latin"], variable: "--font-sans" });
const mono = Geist_Mono({ subsets: ["latin"], variable: "--font-mono" });

export const metadata: Metadata = {
  title: { default: "appled: the command line for Apple devices", template: "%s | appled" },
  description:
    "Find Apple devices on USB and Wi-Fi, look up every software update and manage iCloud devices. Free, for Windows, macOS and Linux.",
};

export const viewport: Viewport = {
  colorScheme: "light dark",
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#ffffff" },
    { media: "(prefers-color-scheme: dark)", color: "#0e1114" },
  ],
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en" className={`${sans.variable} ${mono.variable}`}>
      <body>
        <header className="bar wrap">
          <Link className="logo" href="/">
            appled
          </Link>
          <nav aria-label="Main">
            <Link href="/blog">Blog</Link>
            <Link href="/docs">Docs</Link>
            <Link href="/mcp">MCP</Link>
            <Link href="/jailbreak">Jailbreak</Link>
            <a href={`${REPO}/releases`}>Releases</a>
            <a href={REPO}>GitHub</a>
          </nav>
        </header>
        {children}
        <footer className="foot wrap">
          <p>
            Not affiliated with Apple. Update data from <a href="https://ipsw.me">ipsw.me</a>.
          </p>
          <p>
            <Link href="/docs">Docs</Link>
            <a href={REPO}>Source code</a>
          </p>
        </footer>
      </body>
    </html>
  );
}
