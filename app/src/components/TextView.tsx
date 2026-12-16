import { useEffect, useRef, useState } from "react";
import { position, visualRow, rowCount } from "../rows";
import { fetchLines } from "../api";
import { highlight } from "./highlight";
import { viewportQueue } from "../viewportQueue";
import { useVirtual } from "./useVirtual";

const ROW = 20;

interface Props {
  wraps:[number,number][];
  git:[number,number][];
  onViewport:(v:[number,number])=>void;
  doc: number;
  revision: number;
  lineCount: number;
  /** Lines that carry a diagnostic, for the gutter marker. */
  problemLines: Set<number>;
  /** Line to bring into view; `nonce` makes repeated jumps to it work. */
  target: { line: number; column: number; nonce: number } | null;
}

/** Read-only text viewport: asks Rust only for the lines on screen. */
export function TextView({ wraps, git, onViewport, doc, revision, lineCount, problemLines, target }: Props) {
  const v = useVirtual(rowCount(lineCount,wraps), ROW);
  useEffect(()=>onViewport([v.first,v.first+v.visible-1]),[v.first,v.visible,onViewport]);
  const targetRow = target ? visualRow(wraps,target.line,target.column) : null;
  const [page, setPage] = useState<{ revision: number; first: number; lines: string[] }>({ revision, first: 0, lines: [] });
  const request = useRef(viewportQueue<string[]>()).current;

  useEffect(() => {
    if (!v.viewport) return;
    return request(
      () => fetchLines(doc, revision, v.first, v.visible),
      (lines) => setPage({ revision, first: v.first, lines }),
      () => {},
    );
  }, [request, doc, revision, v.first, v.visible, v.viewport]);

  const { scrollToRow } = v;
  useEffect(() => {
    if (targetRow !== null) scrollToRow(targetRow);
  }, [targetRow, target, scrollToRow]);

  const gutter = String(lineCount).length;

  return (
    <div ref={v.ref} onScroll={v.onScroll} className="h-full overflow-auto bg-bg font-mono text-[12px]">
      <div className="sticky top-0 w-max min-w-full overflow-hidden" style={{ height: v.viewport }}>
        {page.revision === revision && page.lines.map((text, i) => {
          const visual = page.first+i;
          const {line:n,column} = position(wraps,visual);
          const hit = targetRow === visual;
          const changed = git.some(([start,end]) => n >= start && n < end);
          return (
            <div key={visual} className={`flex whitespace-pre ${hit ? "bg-accent-soft" : ""}`} style={{ height: ROW, lineHeight: `${ROW}px` }}>
              <span
                className={`shrink-0 pr-3 pl-2 text-right ${problemLines.has(n) ? "bg-danger/15 text-danger" : changed ? "border-l-2 border-accent text-accent" : "text-muted"}`}
                style={{ width: `${gutter + 3}ch` }}
              >
                {column ? "↳" : n + 1}
              </span>
              <span className="selectable shrink-0">{highlight(text)}</span>
            </div>
          );
        })}
      </div>
      <div style={{ height: Math.max(0, v.spacer - v.viewport) }} />
    </div>
  );
}
