import { useModal } from "./useModal";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowLeft, ArrowRight, History, X } from "lucide-react";
import { compare, type TreeOp, type DiffResult, type DiffRow, type Hit, type Version } from "../api";
import type { Strings } from "../i18n";
import { Button } from "./ui";

export interface CompareChoice {
  id: number;
  title: string;
  source: boolean;
  writable: boolean;
  editable: boolean;
}

interface Props {
  doc: CompareChoice;
  others: CompareChoice[];
  versions: Version[];
  file: string | null;
  merge: (id: number, rev: number, op: TreeOp | string) => Promise<void>;
  onOpenVersion: (version: Version | "git" | "disk") => Promise<number>;
  onRestore: (id: number) => void;
  formatTime: (at: number) => string;
  t: Strings;
  flush: (doc: number) => Promise<unknown>;
  onPick: (doc: number, hit: Hit) => void;
  onClose: () => void;
}

export function ComparePanel({ merge, doc, others, versions, file, onOpenVersion, onRestore, formatTime, t, flush, onPick, onClose }: Props) {
  const modal = useModal<HTMLElement>();
  const [choice, setChoice] = useState(others.length ? "tab:" + others[0].id : "");
  const [base, setBase] = useState<number | null>(others[0]?.id ?? null);
  const [right, setRight] = useState<number | null>(doc.id);
  const [second, setSecond] = useState("tab:" + doc.id);
  const [counts,setCounts]=useState<Record<number,string>>({});
  useEffect(()=>{
    if(!file) return;
    let stale=false;
    void (async()=>{
      for(let i=0;i<versions.length-1 && !stale;i++){
        const newer=versions[i].at;
        try {
          const [count,lines]=await invoke<[number,boolean]>("version_delta",{path:file,newer,older:versions[i+1].at});
          if(!stale) setCounts(prev=>({...prev,[newer]: (lines ? t.lineDelta+" " : "Δ ")+count}));
        } catch { if(!stale) setCounts(prev=>({...prev,[newer]:"—"})); }
      }
    })();
    return ()=>{stale=true;};
  },[file,versions,t]);
  const [busy, setBusy] = useState(false);
  const [offset, setOffset] = useState(0);
  const [reload, setReload] = useState(0);
  const [lineMode, setTextual] = useState(false);
  const choices = [doc, ...others];
  const sourceSelected = choices.some(x => (x.id === base || x.id === right) && x.source);
  const requestedLines = sourceSelected || lineMode;
  const [result, setResult] = useState<DiffResult | null>(null);
  const [error, setError] = useState("");
  const [index, setIndex] = useState(0);
  const list = useRef<HTMLDivElement | null>(null);
  const request = useRef([0,0]);
  const resume = useRef<number | null>(null);
  const linesOnly = sourceSelected || !!result?.linesOnly;
  const textual = linesOnly || lineMode;

  useEffect(() => {
    const escape = (event: KeyboardEvent) => { if (!busy && event.key === "Escape") onClose(); };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [busy, onClose]);

  const choose = async (value: string, side = 0) => {
    resume.current = null;
    const seq = ++request.current[side];
    const setName = side ? setSecond : setChoice;
    const setId = side ? setRight : setBase;
    setName(value);
    setOffset(0);
    setId(null);
    setResult(null);
    setError("");
    const [kind, id] = value.split(":");
    try {
      const version = versions.find((v) => v.at === Number(id));
      const next = kind === "tab" ? Number(id) : await onOpenVersion(version ?? (kind === "disk" ? "disk" : "git"));
      if (seq === request.current[side]) setId(next);
    } catch (e) {
      if (seq === request.current[side]) {
        setName("");
        setError(String(e) === "gitUnavailable" ? t.gitUnavailable : String(e));
      }
    }
  };

  useEffect(() => {
    if (base === null || right === null) return;
    let stale = false;
    setResult(null);
    setError("");
    Promise.all([flush(base), flush(right)])
      .then(() => compare(base, right, requestedLines, offset))
      .then((r) => {
        if (stale) return;
        if (offset > 0 && !r.rows.length) {
          setOffset(Math.max(0, offset - 200));
          return;
        }
        setResult(r);
        const next = resume.current;
        setIndex(next === null ? 0 : Math.max(0, Math.min(next - offset, r.rows.length - 1)));
      }, (e) => { if (!stale) { resume.current = null; setError(String(e)); } });
    return () => { stale = true; };
  }, [base, right, flush, requestedLines, reload, offset]);

  useLayoutEffect(() => {
    if (!result || resume.current === null) return;
    resume.current = null;
    (list.current ?? modal.current)?.focus({ preventScroll: true });
  }, [result, modal]);

  useEffect(() => {
    list.current?.children[index]?.scrollIntoView({ block: "nearest" });
  }, [index, result]);

  const rows = result?.rows ?? [];
  const total = result ? result.added + result.removed + result.changed : 0;
  const canWrite = (id: number | null) => choices.find(x => x.id === id)?.writable;
  const apply = async (row: DiffRow, toRight: boolean) => {
    if (!result || base === null || right === null || busy) return;
    setError("");
    const [src, dst] = toRight ? [base,right] : [right,base];
    const [from, to] = toRight ? [row.before,row.after] : [row.after,row.before];
    const sourceRev = result.revisions[toRight ? 0 : 1];
    const rev = result.revisions[toRight ? 1 : 0];
    setBusy(true);
    try {
      const target = textual ? to?.line ?? row.lineInsert : to?.id ?? row.insertion?.[0];
      if (target == null) throw "mergeConflict";
      await merge(dst, rev, {
        op: "transfer", source: src, revision: sourceRev, line: textual,
        from: from ? (textual ? from.line : from.id) : null,
        to: target, replace: !!to, before: row.insertion?.[1],
      });
      resume.current = offset + result.rows.indexOf(row);
      setResult(null);
      setReload(n=>n+1);
    } catch (e) { setError(t.treeErrors[String(e)] ?? (e === "tooLarge" ? t.mergeLimit : t.mergeConflict)); }
    finally { setBusy(false); }
  };
  const pick = (row: DiffRow | undefined, before = !row?.after) => {
    if (!row || base === null || right === null || busy) return;
    const hit = before ? row.before : row.after;
    if (!hit) return;
    onClose();
    onPick(before ? base : right, hit);
  };

  return (
    <div className="fixed inset-0 z-40 flex justify-center bg-black/25 pt-[8vh]" onMouseDown={busy ? undefined : onClose}>
      <section ref={modal} tabIndex={-1} aria-modal="true" role="dialog" aria-label={t.compare} className="flex h-fit max-h-[84vh] w-[1060px] max-w-[94vw] flex-col overflow-hidden rounded-xl border border-border bg-raised shadow-2xl"
        onMouseDown={(e) => e.stopPropagation()}
        onKeyDown={(e) => {
          if (e.target instanceof HTMLSelectElement || e.target instanceof HTMLButtonElement) return;
          if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
            e.preventDefault();
            const toRight = e.key === "ArrowRight";
            if (rows[index] && canWrite(toRight ? right : base)) void apply(rows[index], toRight);
          } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            setIndex((i) => Math.max(0, Math.min(i + (e.key === "ArrowUp" ? -1 : 1), rows.length - 1)));
          } else if (e.key === "Enter") pick(rows[index]);
        }}>
        <header className="flex items-center gap-2 border-b border-border bg-panel px-3 py-2">
          <div className="flex rounded-lg border border-border p-0.5">
            {[false, true].map((line) => <Button key={String(line)} disabled={busy || (linesOnly && !line)} aria-pressed={textual === line}
              className={line === textual ? "bg-raised shadow-sm" : ""} onClick={() => { resume.current = null; setTextual(line); setOffset(0); }}>
              {line ? t.textDiff : t.dataDiff}
            </Button>)}
          </div>
          {result && <span className="flex gap-3 px-2 font-mono text-xs">
            <span className="text-ok">+{result.added}</span>
            <span className="text-danger">−{result.removed}</span>
            <span className="text-warn">~{result.changed}</span>
          </span>}
          <span className="flex-1"/>
          {right === doc.id && choice.startsWith("ver:") && base !== null && doc.writable &&
            <Button disabled={busy} icon={<History size={14}/>} variant="primary" onClick={() => onRestore(base)}>{t.restore}</Button>}
          <Button disabled={busy} title={t.close} onClick={onClose}><X size={14}/></Button>
        </header>
        <div className="grid grid-cols-2 border-b border-border text-xs">
          {[choice,second].map((value,side) => <label key={side} className="flex min-w-0 items-center gap-2 border-r border-border px-3 py-2 text-muted">
            {side ? t.after : t.before}
            <select autoFocus={!side} disabled={busy} aria-label={side ? t.after : t.compareFrom} className="min-w-0 flex-1 rounded border border-border bg-panel px-2 py-1 text-text"
              value={value} onChange={(e) => void choose(e.target.value, side)}>
              <option value="" disabled>{t.compareChoose}</option>
              {file && <><option value="disk">{t.diskVersion}</option><option value="git">{t.git}</option></>}
              {versions.length > 0 && <optgroup label={t.compareVersions}>
                {versions.map(v => <option key={v.at} value={"ver:"+v.at}>{formatTime(v.at)} · {v.bytes.toLocaleString()} B{counts[v.at] && " · "+counts[v.at]}</option>)}
              </optgroup>}
              <optgroup label={t.compareTabs}>
                {choices.map(o => <option key={o.id} value={"tab:"+o.id}>{o.title}</option>)}
              </optgroup>
            </select>
          </label>)}
        </div>
        {(result?.linesOnly === "invalid" || result?.linesOnly === "duplicates") &&
          <p role="status" className="border-b border-border px-4 py-2 text-xs text-warn">
            {result.linesOnly === "invalid" ? t.diffInvalid : t.diffDuplicates}
          </p>}
        {error && <p role="alert" className="p-3 text-danger">{error}</p>}
        {!choice || !second ? <p className="p-4 text-muted">{file ? t.compareHint : t.compareEmpty}</p> :
          !result ? !error && <p role="status" className="p-4 text-muted">{t.comparing}</p> :
          !rows.length ? <p className="p-4">{textual ? t.sameLines : t.compareSame}</p> :
          <div ref={list} role="list" aria-label={t.diffKeys} tabIndex={0} className="min-h-0 overflow-auto font-mono text-xs">
            {rows.map((row, i) => (
              <div key={i} role="listitem" aria-current={i === index}
                className={`relative grid grid-cols-2 border-b border-border ${i === index ? "bg-accent-soft" : ""}`}
                onMouseMove={() => setIndex(i)}>
                <div className="absolute inset-y-0 left-1/2 flex -translate-x-1/2 items-center gap-0.5">
                  {canWrite(base) && <Button tabIndex={i === index ? 0 : -1} disabled={busy} className="h-5 bg-panel px-1" title={t.mergeLeft} onClick={() => void apply(row,false)}><ArrowLeft size={13}/></Button>}
                  {canWrite(right) && <Button tabIndex={i === index ? 0 : -1} disabled={busy} className="h-5 bg-panel px-1" title={t.mergeRight} onClick={() => void apply(row,true)}><ArrowRight size={13}/></Button>}
                </div>
                {[row.before, row.after].map((side, j) => (
                  <button key={j} disabled={!side} tabIndex={-1} title={side?.preview} onClick={() => pick(row, j === 0)}
                    className={`flex min-w-0 items-baseline gap-2 px-9 py-1.5 text-left disabled:bg-panel ${j ? "text-ok" : "border-r border-border text-danger"}`}>
                    {side && <>
                      <span>{j ? "+" : "−"}</span>
                      <span title={side.path} className="max-w-[48%] shrink-0 truncate text-muted">{side.path}</span>
                      <span className="selectable min-w-0 whitespace-pre-wrap break-all">{side.preview}</span>
                      {row.noEol[j] && <span className="shrink-0 text-muted">· {t.noEol}</span>}
                    </>}
                  </button>
                ))}
              </div>
            ))}
          </div>}
        {result && !!rows.length && <footer className="flex items-center gap-2 px-4 py-2 text-xs text-muted">
          <span role="status">{total > rows.length ? [offset+1,"–",offset+rows.length," / ",total].join("") : t.differences(rows.length,total)}
            {!textual && " · " + t.compareNote}{result.positional && " · " + t.positional}</span>
          <span className="ml-auto">{t.diffKeys}</span>
          {total > rows.length && <>
            <Button title={t.prev} disabled={busy || !offset} onClick={() => setOffset(Math.max(0, offset - 200))}><ArrowLeft size={14}/></Button>
            <Button title={t.next} disabled={busy || offset + rows.length >= total} onClick={() => setOffset(offset + rows.length)}><ArrowRight size={14}/></Button>
          </>}
        </footer>}
      </section>
    </div>
  );
}
