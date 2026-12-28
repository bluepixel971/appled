import type { Metadata } from "next";
import { Install } from "../../components/install";
import { type Entry, SECTIONS } from "../../lib/docs";

export const metadata: Metadata = {
  title: "Docs",
  description: "Every appled command and option, with examples.",
};

function Rows({ rows, head }: { rows: [string, string][]; head?: [string, string] }) {
  return (
    <table className="rows">
      {head && (
        <thead>
          <tr>
            <th scope="col">{head[0]}</th>
            <th scope="col">{head[1]}</th>
          </tr>
        </thead>
      )}
      <tbody>
        {rows.map(([name, about]) => (
          <tr key={name}>
            <th scope="row">{head ? name : <code>{name}</code>}</th>
            <td>{about}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Command({ entry }: { entry: Entry }) {
  return (
    <div className="entry">
      <h3>
        <code>{entry.usage}</code>
      </h3>
      <p>{entry.about}</p>
      {entry.options && <Rows rows={entry.options} />}
      {entry.examples && (
        <pre className="shell">
          {entry.examples.map((example) => (
            <span key={example} className="example">
              <span className="prompt">$</span> {example}
            </span>
          ))}
        </pre>
      )}
    </div>
  );
}

export default function Docs() {
  return (
    <div className="docs wrap">
      <nav aria-label="On this page">
        <ul>
          <li>
            <a href="#start">Get started</a>
          </li>
          {SECTIONS.map((section) => (
            <li key={section.id}>
              <a href={`#${section.id}`}>{section.title}</a>
            </li>
          ))}
        </ul>
      </nav>
      <main>
        <h1>Docs</h1>
        <section id="start">
          <h2>Get started</h2>
          <p>
            Download appled and start it. To run it from any folder, move the file to one that is in
            your PATH. Every command explains itself with --help.
          </p>
          <Install />
        </section>
        {SECTIONS.map((section) => (
          <section key={section.id} id={section.id}>
            <h2>{section.title}</h2>
            {section.intro?.map((text) => <p key={text}>{text}</p>)}
            {section.table && <Rows rows={section.table.rows} head={section.table.head} />}
            {section.entries?.map((entry) => <Command key={entry.usage} entry={entry} />)}
            {section.after?.map((text) => <p key={text}>{text}</p>)}
          </section>
        ))}
      </main>
    </div>
  );
}
