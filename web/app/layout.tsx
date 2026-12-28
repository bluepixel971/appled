import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "appled: every Apple device, from your terminal",
  description:
    "A free command-line app for Windows, macOS and Linux. Detect Apple devices live, look up every software update, and manage iCloud devices.",
};

export const viewport: Viewport = { themeColor: "#030a06", colorScheme: "dark" };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
