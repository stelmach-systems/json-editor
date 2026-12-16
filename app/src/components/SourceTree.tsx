import { useEffect, useRef, useState } from "react";
import { closeDocument, newDocument, pathFormats, type DocInfo, type Opened, type SourceFormat, type ViewState } from "../api";
import type { Strings } from "../i18n";
import { TreeView } from "./TreeView";
import { Button } from "./ui";

// Source tabs keep their own bytes. The JSON projection is disposable and never saved over them.
export function useProjection(info: DocInfo, mode: SourceFormat | null, read: () => string | undefined,
  publish: (info: DocInfo, text: string) => void, t: Strings) {
  const [projection, setProjection] = useState<Opened | null>(null);
  const last = useRef({read, publish});
  last.current = {read, publish};
  useEffect(() => {
    setProjection(null);
    const raw = last.current.read();
    if (!mode || raw === undefined) return;
    let stale = false;
    let id: number | undefined;
    const valid = () => !stale && raw === last.current.read();
    async function parse(text: string, dialect: SourceFormat) {
      try {
        const { convert } = await import("../convert");
        if (!valid()) return;
        const json = convert(text, dialect);
        if (!json) throw Error("invalidDocument");
        const opened = await newDocument(json, "json");
        if (!valid()) { await closeDocument(opened.info.id); return; }
        id = opened.info.id;
        setProjection(opened);
        last.current.publish({...info, nodeCount:opened.info.nodeCount, diagnostics:[], diagnosticCount:0},text);
      } catch (e) {
        if (!valid()) return;
        const error = e as {message?:string;linePos?:{line:number;col:number}[];line?:number;column?:number};
        const pos = error.linePos?.[0];
        const line = Math.max(0,(pos?.line ?? error.line ?? 1)-1);
        const column = Math.max(0,(pos?.col ?? error.column ?? 1)-1);
        const problem = error.message && error.message !== "invalidDocument" ? error.message.slice(0,320) : t.sourceProblem;
        last.current.publish({...info, nodeCount:0, diagnosticCount:1,
          diagnostics:[{line,column,problem,node:null,repairable:false}]},text);
      }
    }
    void parse(raw,mode);
    return () => { stale = true; if (id !== undefined) void closeDocument(id); };
  },[info.revision,mode,t]);
  return projection;
}

export function SourceTree({ projection, t, session, open, report }: {
  projection: Opened; t:Strings; session: ViewState; open: (s:string)=>void; report: (s:string)=>void;
}) {
  const [selected, select] = useState<number | null>(null);
  const [path, setPath] = useState("$");
  const {id,revision} = projection.info;
  return <section className="flex h-full flex-col">
    <header className="flex items-center gap-1 border-b border-border bg-panel px-2 py-1 text-xs">
      <span data-tip={t.sourceHint} className="mr-auto truncate text-muted">{t.sourceTree}</span>
      <Button title={t.sourceHint} onClick={() => open(projection.text!)}>{t.sourceJson}</Button>
    </header>
    <div className="min-h-0 flex-1">
      <TreeView session={session} doc={id} rev={revision} editable={false} selected={selected}
        onSelect={row => { select(row.id); void pathFormats(id,row.id).then(p => setPath(p.jsonPath),()=>{}); }}
        reveal={null} history={null} editRequest={null} onMenu={()=>{}} onAdd={()=>{}} onEdit={()=>{}} t={t} onError={report}/>
    </div>
    <code className="selectable truncate border-t border-border px-3 py-1 text-xs text-muted" title={path}>{path}</code>
  </section>;
}
