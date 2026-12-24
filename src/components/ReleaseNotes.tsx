import type { ReactNode } from "react";

type Block = { kind: "title" | "text"; text: string } | { kind: "list"; items: string[] };

/** Découpe les notes (Markdown simple du changelog) en titres, listes et paragraphes. */
function parse(notes: string): Block[] {
  const blocks: Block[] = [];
  let gap = true;
  for (const raw of notes.split(/\r?\n/)) {
    const line = raw.trim();
    const last = blocks[blocks.length - 1];
    const item = line.match(/^[-*+]\s+(.*)$/)?.[1];
    const title = line.match(/^#{1,6}\s+(.*)$/)?.[1];
    if (!line) {
      gap = true;
      continue;
    }
    if (item != null) {
      if (last?.kind === "list") last.items.push(item);
      else blocks.push({ kind: "list", items: [item] });
    } else if (title != null) {
      blocks.push({ kind: "title", text: title });
    } else if (!gap && last && last.kind !== "title") {
      // Suite d'une ligne coupée dans le changelog.
      if (last.kind === "list") last.items[last.items.length - 1] += ` ${line}`;
      else last.text += ` ${line}`;
    } else {
      blocks.push({ kind: "text", text: line });
    }
    gap = false;
  }
  return blocks;
}

/** Seul le gras est mis en forme : tout le reste, HTML compris, est affiché comme du texte. */
function inline(text: string): ReactNode[] {
  return text.split(/\*\*(.+?)\*\*/g).map((part, i) => (i % 2 ? <strong key={i}>{part}</strong> : part));
}

export function ReleaseNotes({ title, notes }: { title: string; notes: string }) {
  return (
    <div className="release-notes">
      <span className="eyebrow">{title}</span>
      {parse(notes).map((b, i) =>
        b.kind === "list" ? (
          <ul key={i}>
            {b.items.map((t, j) => (
              <li key={j}>{inline(t)}</li>
            ))}
          </ul>
        ) : b.kind === "title" ? (
          <h4 key={i}>{inline(b.text)}</h4>
        ) : (
          <p key={i}>{inline(b.text)}</p>
        ),
      )}
    </div>
  );
}
