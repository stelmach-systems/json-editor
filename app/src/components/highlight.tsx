import type { ReactNode } from "react";

const TOKEN = /("(?:[^"\\]|\\.)*"?)(\s*:)?|(-?\d[\d.eE+-]*)|\b(true|false|null)\b|([{}[\],:])/g;

/** Colours one line of JSON. Works per line, so it never scans the file. */
export function highlight(line: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let key = 0;
  for (const m of line.matchAll(TOKEN)) {
    const at = m.index;
    if (at > last) out.push(line.slice(last, at));
    if (m[1] !== undefined) {
      out.push(
        <span key={key++} className={m[2] ? "syn-key" : "syn-string"}>
          {m[1]}
        </span>,
      );
      if (m[2]) {
        out.push(
          <span key={key++} className="syn-punct">
            {m[2]}
          </span>,
        );
      }
    } else if (m[3] !== undefined) {
      out.push(
        <span key={key++} className="syn-number">
          {m[3]}
        </span>,
      );
    } else if (m[4] !== undefined) {
      out.push(
        <span key={key++} className="syn-literal">
          {m[4]}
        </span>,
      );
    } else {
      out.push(
        <span key={key++} className="syn-punct">
          {m[5]}
        </span>,
      );
    }
    last = at + m[0].length;
  }
  if (last < line.length) out.push(line.slice(last));
  return out;
}
