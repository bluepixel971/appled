import type { NextConfig } from "next";

const config: NextConfig = {
  // Plain files, as GitHub Pages serves them
  output: "export",
  // Set by the Pages workflow: the site lives under /appled there.
  basePath: process.env.BASE_PATH || undefined,
  // Makes both /docs and /docs/ work on GitHub Pages
  trailingSlash: true,
};

export default config;
