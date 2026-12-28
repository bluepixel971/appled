import Link from "next/link";
import { Post, postMetadata } from "../../../components/post";

const SLUG = "mcp-server";
export const metadata = postMetadata(SLUG);

export default function Page() {
  return (
    <Post slug={SLUG}>
      <p>
        AI apps know a lot about iPhones in general and nothing about the one on your desk. From
        version 0.1.1, appled can tell them. It includes a server for the Model Context Protocol, or
        MCP, which is how apps like Claude use outside tools.
      </p>
      <p>
        Once it is connected, you can ask whether the devices around you are up to date. The AI runs
        a scan, looks up the newest version for each model, and compares.
      </p>
      <h2>Setting it up</h2>
      <p>In Claude Code, it is one command:</p>
      <pre className="shell">
        <span className="prompt">$</span> claude mcp add --scope user appled -- appled mcp
      </pre>
      <p>
        The <Link href="/mcp">MCP page</Link> has the steps for Claude Desktop and other apps.
      </p>
      <h2>What we left out</h2>
      <p>
        appled can do more than its MCP server offers. In the terminal, it signs in to iCloud, shows
        where your devices are and can put them in lost mode. None of that is available to an AI. A
        misunderstood question should not be able to lock your phone.
      </p>
      <p>
        Scan results leave out serial numbers and network addresses, since they would be sent to an
        AI service and do not help with the answer. Device names are included, and those often
        contain a first name.
      </p>
      <p>
        Names bring another risk: anyone on your network can name a device, even with a sentence
        that reads like a command. The server tells the AI to treat names as data. That lowers the
        risk but does not remove it, which is one more reason why every tool can only read.
      </p>
    </Post>
  );
}
