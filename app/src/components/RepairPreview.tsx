import { useEffect, useRef } from "react";
import { MergeView } from "@codemirror/merge";
import { EditorState } from "@codemirror/state";
import { EditorView, lineNumbers } from "@codemirror/view";
import type { Transformed } from "../api";
import type { Strings } from "../i18n";
import { Button } from "./ui";

export type Proposal = Transformed & { original: string };

export function RepairPreview({ proposal, t, finish }: {
  proposal: Proposal; t: Strings; finish: (apply: boolean) => void;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const dialog = box.current!;
    dialog.showModal();
    const extensions = [EditorState.readOnly.of(true), EditorView.editable.of(false), lineNumbers(),
      EditorView.theme({
        "&": { backgroundColor: "var(--bg)", color: "var(--text)" },
        ".cm-scroller": { fontFamily: "var(--mono)", fontSize: "12px", lineHeight: "20px" },
        ".cm-gutters": { backgroundColor: "var(--panel)", color: "var(--muted)", border: "none" },
      })];
    const merge = new MergeView({
      parent: host.current!,
      a: { doc: proposal.original, extensions },
      b: { doc: proposal.text, extensions },
      collapseUnchanged: { margin: 3, minSize: 8 },
      diffConfig: { scanLimit: 500, timeout: 200 },
    });
    const first = merge.chunks[0];
    if (first) {
      for (const [view, pos] of [[merge.a, first.fromA], [merge.b, first.fromB]] as const) {
        const offset = pos + (view === merge.a ? first.changes[0]?.fromA ?? 0 : first.changes[0]?.fromB ?? 0);
        view.dispatch({ effects: EditorView.scrollIntoView(Math.min(offset, view.state.doc.length), { x: "center" }) });
      }
    }
    return () => { merge.destroy(); dialog.close(); };
  }, [proposal]);

  return (
    <dialog ref={box} aria-label={t.preview} onCancel={() => finish(false)}
      className="m-auto w-[1040px] max-w-[94vw] overflow-hidden rounded-xl border border-border bg-raised text-text shadow-2xl backdrop:bg-black/25">
      <div className="flex items-center justify-between gap-3 px-4 py-3">
        <h2 className="font-semibold">{t.preview}</h2>
        <span className={proposal.remaining ? "text-warn" : "text-muted"}>{t.review(proposal.fixed, proposal.remaining)}</span>
      </div>
      <div className="grid grid-cols-2 border-y border-border bg-panel text-xs font-medium">
        <div className="px-4 py-2">{t.beforeRepair}</div>
        <div className="border-l border-border px-4 py-2">{t.afterRepair}</div>
      </div>
      <div ref={host} className="selectable [&_.cm-mergeView]:max-h-[60vh] [&_.cm-mergeView]:min-h-28 [&_.cm-mergeView]:overflow-auto" />
      <div className="flex justify-end gap-2 border-t border-border p-3">
        <Button onClick={() => finish(false)}>{t.cancel}</Button>
        <Button variant="primary" onClick={() => finish(true)}>{t.apply}</Button>
      </div>
    </dialog>
  );
}
