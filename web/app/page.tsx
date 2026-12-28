import { Demo } from "../components/demo";
import { Install } from "../components/install";

const REPO = "https://github.com/bluepixel971/appled";

const COMMANDS: [string, string][] = [
  ["appled", "Open the full-screen interface"],
  ["appled scan --only iphone,appletv", "Watch devices on USB and Wi-Fi"],
  ['appled updates "iPhone 16" --signed', "List updates Apple still lets you install"],
  ["appled identify A2483", "Name a device from the number printed on it"],
  ["appled releases --only ipados", "See what Apple released lately"],
  ["appled install driver", "Get only the Windows driver, without iTunes"],
  ["appled icloud auth login", "Sign in; repeat for more accounts"],
  ['appled icloud sound "My iPhone"', "Find a device by ear"],
];

export default function Page() {
  return (
    <>
      <header className="bar">
        <a className="logo" href="#top">
          <span aria-hidden="true">&gt;_</span> appled
        </a>
        <nav aria-label="Main">
          <a href="#install">Install</a>
          <a href="#commands">Commands</a>
          <a href={REPO}>GitHub</a>
        </nav>
      </header>

      <main id="top">
        <section className="hero">
          <h1>Every Apple device, from your terminal.</h1>
          <p>
            Plug in an iPhone and appled names it. It spots the Apple TV and HomePod on your Wi-Fi
            too, looks up every software update, and works on Windows, macOS and Linux.
          </p>
          <Demo />
        </section>

        <section id="install">
          <h2>Install</h2>
          <p>One file, free and open to read. Paste this and it starts.</p>
          <Install />
        </section>

        <section id="commands">
          <h2>Commands</h2>
          <p>
            Everything in the interface also works as a command. Add <code>--json</code> to use the
            result in a script.
          </p>
          <dl className="commands">
            {COMMANDS.map(([command, about]) => (
              <div key={command}>
                <dt>
                  <code>{command}</code>
                </dt>
                <dd>{about}</dd>
              </div>
            ))}
          </dl>
        </section>

        <section id="privacy">
          <h2>Your Apple Account</h2>
          <p>
            appled signs in to Apple directly. Your password is never saved, and never sent: Apple
            only receives proof that you know it. The sign-in is kept in a file on your computer
            until you disconnect.
          </p>
          <p>
            Apple offers no official way for apps to do this. appled talks to iCloud the way
            icloud.com does, so Apple can change or block it at any time.
          </p>
        </section>
      </main>

      <footer>
        <p>
          Not affiliated with Apple. Update data comes from <a href="https://ipsw.me">ipsw.me</a>.
        </p>
        <a href={REPO}>Source on GitHub</a>
      </footer>
    </>
  );
}
