import { useEffect, useMemo, useRef, useState } from "react";
import { previewBulk, type BulkOp, type BulkSample, type Row } from "../api";
import type { Strings } from "../i18n";
import { Button } from "./ui";

export type BulkTarget = { type: "organize" | "replace"; row: Row; path: string; selection?: [number,number]; revision: number };
export function BulkPanel({ target, t, doc, close, apply }: {
  target: BulkTarget; t: Strings; doc: number; close: () => void; apply: (op: BulkOp) => Promise<void>;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const object = target.row.kind === "object";
  const replacing = target.type === "replace";
  const [kind, setKind] = useState<BulkOp["kind"]>(replacing ? "replace" : object ? "sortKeys" : "sortArray");
  const [desc, setDesc] = useState(false);
  const [field, setField] = useState("");
  const [query, setQuery] = useState("");
  const [replacement, setReplacement] = useState("");
  const [scope, setScope] = useState("all");
  const [regex, setRegex] = useState(false);
  const [sensitive, setSensitive] = useState(false);
  const [restricted, setRestricted] = useState(!!target.selection);
  const [index, setIndex] = useState(0);
  const [sample, setSample] = useState<BulkSample | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const operation = useMemo<BulkOp>(() => kind === "replace"
    ? { kind, query, replacement, scope, regex, sensitive, selection: restricted ? target.selection : undefined }
    : { kind, desc, field, node: target.row.id },
  [kind, query, replacement, scope, regex, sensitive, restricted, target, desc, field]);
  useEffect(() => {
    const modal = box.current!;
    modal.showModal();
    return () => modal.close();
  }, []);
  const message = (e: unknown) => e === "invalidRegex" ? t.invalidRegex : e === "selectionLimit" ? t.bulkLimit :
    e === "tooLarge" ? t.tooLarge : t.treeErrors[String(e)] ?? String(e);
  useEffect(() => {
    let stale = false;
    setError(""); setSample(null); setIndex(0);
    const timer = window.setTimeout(() => {
      previewBulk(doc, target.revision, operation).then((s) => { if (!stale) setSample(s); },
        (e) => { if (!stale) setError(message(e)); });
    }, 170);
    return () => { stale = true; window.clearTimeout(timer); };
  }, [doc, target, operation]);
  const run = async (single?: number) => {
    setBusy(true);
    try {
      const op = operation.kind === "replace" ? { ...operation, single } : operation;
      if (single !== undefined) {
        const one = await previewBulk(doc, target.revision, op);
        if (!one.valid || one.protected) { setError(one.protected ? t.treeErrors.commentBoundary : t.invalidResult); return; }
      }
      await apply(op);
      close();
    } catch (e) { setError(message(e)); }
    finally { setBusy(false); }
  };
  const input = "selectable min-w-0 flex-1 rounded-md border border-border bg-bg px-2.5 py-1.5 font-mono text-xs";
  const title = t[target.type];
  return <dialog ref={box} aria-label={title} onCancel={(e) => { e.preventDefault(); if (!busy) close(); }}
    className="m-auto w-[680px] max-w-[94vw] rounded-xl border border-border bg-raised text-text shadow-2xl backdrop:bg-black/25">
    <div className="flex max-h-[83vh] flex-col">
      <fieldset disabled={busy} className="space-y-3 p-4 text-xs">
        <h2 className="text-sm font-semibold">{title}</h2>
        {replacing ? <>
          <div className="flex gap-2">
            <input autoFocus className={input} value={query} aria-label={t.findText} placeholder={t.findText} onChange={(e) => setQuery(e.target.value)}/>
            <input className={input} value={replacement} aria-label={t.replacement} placeholder={t.replacement} onChange={(e) => setReplacement(e.target.value)}/>
          </div>
          <div className="flex flex-wrap items-center gap-3">
            <select className="rounded border border-border bg-bg p-1" value={scope} onChange={(e) => setScope(e.target.value)}>
              {(["all","keys","values"] as const).map((s) => <option value={s} key={s}>{t.scopeLabels[s]}</option>)}
            </select>
            <label><input type="checkbox" checked={regex} onChange={(e) => setRegex(e.target.checked)}/> {t.regex}</label>
            <label><input type="checkbox" checked={sensitive} onChange={(e) => setSensitive(e.target.checked)}/> {t.caseSensitive}</label>
            <label data-tip={!target.selection ? t.selectFirst : undefined}><input type="checkbox" disabled={!target.selection} checked={restricted} onChange={(e) => setRestricted(e.target.checked)}/> {t.inSelection}</label>
          </div>
        </> : <>
          <p className="truncate text-muted">{t.scopeContainer} · <code>{target.path}</code></p>
          <div className="flex items-center gap-3">
            <select className="rounded border border-border bg-bg p-1.5" value={kind} onChange={(e) => setKind(e.target.value as BulkOp["kind"])}>
              {(object ? ["sortKeys","stripNull"] as const : ["sortArray","unique","stripNull"] as const).map((s) => <option key={s} value={s}>{t[s]}</option>)}
            </select>
            {kind === "sortArray" && <input className={input} placeholder={t.arrayField} aria-label={t.arrayField} value={field} onChange={(e) => setField(e.target.value)} />}
            {kind.startsWith("sort") && <label><input type="checkbox" checked={desc} onChange={(e) => setDesc(e.target.checked)} /> {t.descOrder}</label>}
          </div>
        </>}
      </fieldset>
      <div className="min-h-12 overflow-auto border-y border-border bg-bg font-mono text-xs">
        {sample?.rows.map(([line, column, a, b], i) => <button key={i} className="grid w-full grid-cols-[68px_1fr_1fr] gap-3 px-3 py-1.5 text-left hover:bg-panel aria-pressed:bg-accent-soft"
          aria-pressed={i === index} onClick={() => setIndex(i)}>
          <span className="text-muted">{line + 1}:{column + 1}</span>
          <span className="whitespace-pre-wrap break-all text-danger">{a || "∅"}</span>
          <span className="whitespace-pre-wrap break-all text-ok">{b || "∅"}</span>
        </button>)}
        {!sample?.count && !error && <p className="p-3 text-muted">{sample ? t.noChanges : "…"}</p>}
      </div>
      {(error || sample?.protected || sample && !sample.valid) &&
        <p role="alert" className="px-4 pt-2 text-xs text-danger">{error || (sample?.protected ? t.treeErrors.commentBoundary : t.invalidResult)}</p>}
      <footer className="flex items-center gap-2 p-3">
        <span className="mr-auto text-xs text-muted" role="status" data-tip={t.bulkLimit}>{sample && t.results(sample.rows.length,sample.count)}</span>
        <Button disabled={busy} onClick={close}>{t.cancel}</Button>
        {replacing && <Button disabled={busy || !sample?.count} onClick={() => void run(index)}>{t.replaceOne}</Button>}
        <Button variant="primary" disabled={busy || !sample?.count || !sample.valid || sample.protected}
          onClick={() => void run()}>{replacing ? t.replaceAll : t.applyChanges}</Button>
      </footer>
    </div>
  </dialog>;
}
