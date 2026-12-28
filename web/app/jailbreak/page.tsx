import type { Metadata } from "next";
import Link from "next/link";
import { Checker } from "../../components/checker";
import { CHECKED, CHIPS, TOOLS } from "../../lib/jailbreak";

export const metadata: Metadata = {
  title: "Jailbreak",
  description:
    "Which iPhones and iPads can be jailbroken, with which tool, and what to know before you do.",
};

const SECTIONS = [
  ["check", "Check your device"],
  ["tools", "The tools"],
  ["before", "Before you start"],
  ["scams", "Avoid fakes"],
  ["law", "Is it legal?"],
];

export default function Jailbreak() {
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
        <h1>Jailbreak</h1>
        <p className="lead">
          A jailbreak removes Apple&apos;s limits on an iPhone or iPad you own, so you can change
          the system and install software from outside the App Store. Whether it is possible depends
          on the chip and the exact version. There is none for iOS 27.
        </p>

        <section id="check">
          <h2>Check your device</h2>
          <Checker />
          <p>
            Not sure what you have? Plug it in and run <code>appled scan</code> to see the model and
            version. appled itself does not jailbreak anything.
          </p>
          <div className="scroll">
            <table className="matrix">
              <thead>
                <tr>
                  <th scope="col">Chip</th>
                  <th scope="col">Dopamine</th>
                  <th scope="col">palera1n</th>
                  <th scope="col">checkra1n</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <th scope="row">{CHIPS[0].chip}</th>
                  <td>15.0 to 18.7.1</td>
                  <td>15.0 and later</td>
                  <td>12.0 to 14.8.1</td>
                </tr>
                <tr>
                  <th scope="row">{CHIPS[1].chip}</th>
                  <td>15.0 to 18.7.1, 26.0 to 26.0.1</td>
                  <td>No</td>
                  <td>No</td>
                </tr>
                <tr>
                  <th scope="row">{CHIPS[2].chip}</th>
                  <td>15.0 to 17.3.1</td>
                  <td>No</td>
                  <td>No</td>
                </tr>
                <tr>
                  <th scope="row">{CHIPS[3].chip}</th>
                  <td>No</td>
                  <td>No</td>
                  <td>No</td>
                </tr>
              </tbody>
            </table>
          </div>
          <p>From the projects&apos; own pages, checked on {CHECKED}.</p>
        </section>

        <section id="tools">
          <h2>The tools</h2>
          {Object.values(TOOLS).map((tool) => (
            <div className="entry" key={tool.name}>
              <h3>{tool.name}</h3>
              <p>
                {tool.kind}. {tool.about}
              </p>
              <p>
                <a href={tool.site}>Official site</a>
                {tool.guide !== tool.site && (
                  <>
                    {" · "}
                    <a href={tool.guide}>Step-by-step guide</a>
                  </>
                )}
              </p>
            </div>
          ))}
        </section>

        <section id="before">
          <h2>Before you start</h2>
          <ul className="points">
            <li>
              <b>Back up.</b> A jailbreak can cause crashes and data loss, and the way back may be to
              erase the device.
            </li>
            <li>
              <b>Do not update.</b> Updating removes the jailbreak, and you can only go back to a
              version that Apple still signs. See which with{" "}
              <code>appled updates &quot;iPhone 11&quot; --signed --type ipsw</code>.
            </li>
            <li>
              <b>Use a spare device.</b> A jailbreak takes away protections against malware. Keep it
              off the phone with your banking apps; some of them refuse to run anyway.
            </li>
            <li>
              <b>Expect no help from Apple.</b> It breaks the software license, and{" "}
              <a href="https://support.apple.com/guide/iphone/unauthorized-modification-of-ios-iph9385bb26a/ios">
                Apple may deny service
              </a>{" "}
              for the device.
            </li>
          </ul>
        </section>

        <section id="scams">
          <h2>Avoid fakes</h2>
          <p>
            Many sites promise a jailbreak for every version. The real tools are free and their
            download links are above. Leave if a site asks for payment, a survey, a configuration
            profile or your Apple Account password, or offers a jailbreak for iOS 27.
          </p>
          <p>
            A jailbreak also does not remove Activation Lock. For a device you bought used, ask the
            previous owner to remove it from their account.
          </p>
        </section>

        <section id="law">
          <h2>Is it legal?</h2>
          <p>
            In the United States, copyright rules have an{" "}
            <a href="https://www.ecfr.gov/current/title-37/chapter-II/subchapter-A/part-201/section-201.40">
              exemption
            </a>{" "}
            for jailbreaking phones and tablets to run lawfully obtained apps. It is reviewed every
            three years. Other countries have their own rules. Pirating apps is illegal with or
            without a jailbreak.
          </p>
          <p>
            For looking up versions and finding devices, see the <Link href="/docs">docs</Link>.
          </p>
        </section>
      </main>
    </div>
  );
}
