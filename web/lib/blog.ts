export type Post = { slug: string; title: string; summary: string; date: string };

/** Newest first */
export const POSTS: Post[] = [
  {
    slug: "mcp-server",
    title: "Ask Claude about the iPhone on your desk",
    summary: "appled gets an MCP server. Here is what it shares with an AI, and what it does not.",
    date: "2026-12-28",
  },
  {
    slug: "windows-without-itunes",
    title: "Reading an iPhone on Windows without iTunes",
    summary: "How appled finds the model and iOS version with nothing from Apple installed.",
    date: "2026-12-28",
  },
];

export const longDate = (date: string) =>
  new Date(date).toLocaleDateString("en-GB", {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });
