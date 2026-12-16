import { useModal } from "./useModal";
import { useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { ArrowDown, ArrowUp, ChevronLeft, ChevronRight, Download, FileCheck2, Table2, X } from "lucide-react";
import { table, validateSchema, type Issue, type Row, type TablePage, type TableQuery } from "../api";
import type { Strings } from "../i18n";
import { Catalog } from "./Catalog";
import { Button } from "./ui";

interface Props {
  doc: number;
  selected: number | null;
  tool: "table" | "schema";
  schema: string | null;
  onSchema: (path: string | null) => void;
  onClose: () => void;
  onPick: (row: Pick<Row, "id" | "line" | "column">) => void;
  t: Strings;
}

export function DataPanel({ doc, selected, tool, schema, onSchema, onClose, onPick, t }: Props) {
  const modal = useModal<HTMLElement>();
  const [query, setQuery] = useState<TableQuery>({ node: selected, filters: {}, sort: null, desc: false });
  const [first, setFirst] = useState(0);
  const [page, setPage] = useState<TablePage | null>(null);
  const [issues, setIssues] = useState<Issue[] | null>(null);
  const [error, setError] = useState("");
  const [catalog, setCatalog] = useState(false);
  const [busy, setBusy] = useState(false);
  const grid = tool === "table";
  const choose = async () => {
    const path = await open({ multiple: false, filters: [{ name: "JSON Schema", extensions: ["json"] }] });
    if (path) { setCatalog(false); onSchema(path); }
  };
  const exportCsv = async () => {
    const file = await save({ defaultPath: "data.csv", filters: [{ name: "CSV", extensions: ["csv"] }] });
    if (!file) return;
    setBusy(true);
    try { await table(doc, query, 0, file); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };

  useEffect(() => {
    let stale = false;
    setError("");
    setIssues(null);
    if (!grid && !schema) { setIssues(null); setError(''); setBusy(false); return; }
    setBusy(true);
    const timer = window.setTimeout(async () => {
      try {
        if (grid) {
          const result = await table(doc, query, first);
          if (!stale) setPage(result);
        } else if (schema) {
          const result = await validateSchema(doc, schema);
          if (!stale) setIssues(result);
        }
      } catch (e) {
        const key = String(e);
        if (!stale) setError(key === "schemaReference" || key === "schemaBudget" || key === "schemaNumber" || key === "invalidDocument" || key === "duplicateKeys" || key === "noArray" || key === "wideTable" || key === "duplicateColumns" ? t[key] : key);
      } finally { if (!stale) setBusy(false); }
    }, grid ? 150 : 0);
    return () => { stale = true; window.clearTimeout(timer); };
  }, [doc, grid, first, query, schema, t]);

  const update = (patch: Partial<TableQuery>) => {
    setFirst(0);
    setQuery((q) => ({ ...q, ...patch }));
  };
  return (
    <div className="fixed inset-0 z-40 flex items-start justify-center bg-black/25 pt-[8vh]" onMouseDown={onClose}>
      <section ref={modal} tabIndex={-1} aria-modal="true" role="dialog" aria-label={grid ? t.table : "JSON Schema"} className="flex max-h-[84vh] w-[1080px] max-w-[94vw] flex-col overflow-hidden rounded-xl border border-border bg-raised shadow-2xl"
        onMouseDown={(e) => e.stopPropagation()} onKeyDown={(e) => e.key === "Escape" && onClose()}>
        <header className="flex items-center gap-2 border-b border-border bg-panel px-3 py-2">
          {grid ? <Table2 size={16}/> : <FileCheck2 size={16}/>}
          <strong>{grid ? t.table : "JSON Schema"}</strong>
          {busy && <span className="text-muted">{t.checking}</span>}
          <span className="flex-1"/>
          {grid && page && <>
            <span className="text-xs tabular-nums text-muted">{page.total ? first + 1 : 0}–{first + page.rows.length} / {page.total}</span>
            <Button title={t.prev} disabled={busy || first === 0} onClick={() => setFirst(first - 100)}><ChevronLeft size={14}/></Button>
            <Button title={t.next} disabled={busy || first + 100 >= page.total} onClick={() => setFirst(first + 100)}><ChevronRight size={14}/></Button>
            <Button disabled={busy} icon={<Download size={14}/>} onClick={() => void exportCsv()}>{t.exportCsv}</Button>
          </>}
          {!grid && <>
            <select className="rounded border border-border bg-bg p-1 text-xs" data-tip={t.externalRefs} aria-label="SchemaStore" value={schema?.startsWith("store:") ? schema : ""} onChange={e => { setCatalog(false); onSchema(e.target.value || null); }}>
              <option value="">SchemaStore · {t.noneSchema}</option>
              {["package.json","tsconfig.json",".babelrc",".eslintrc"].map(name => <option value={"store:" + name} key={name}>{name}</option>)}
            </select>
            <Button aria-pressed={catalog} onClick={()=>setCatalog(x=>!x)}>SchemaStore</Button>
            {schema && <Button onClick={() => onSchema(null)}>{t.detach}</Button>}
            <span title={schema ?? ""} className="truncate text-xs text-muted">{schema?.split("/").pop() ?? t.schema}</span>
            <Button title={t.localRefs} variant="primary" onClick={() => void choose()}>{t.chooseSchema}</Button>
          </>}
          <Button autoFocus title={t.close} onClick={onClose}><X size={14}/></Button>
        </header>
        {catalog && <Catalog t={t} select={path=>{setCatalog(false);onSchema(path);}}/>}
        {!catalog && error && <p className="selectable p-4 text-danger">{error}</p>}
        {page && <div className="min-h-0 overflow-auto">
          <table className="w-full border-separate border-spacing-0 text-left font-mono text-xs">
            <thead className="sticky top-0 bg-panel"><tr>
              <th className="border-b border-border px-3 text-muted">#</th>
              {page.columns.map((col) => (
                <th key={col} className="min-w-36 border-b border-l border-border p-2" aria-sort={query.sort === col ? query.desc ? "descending" : "ascending" : "none"}>
                  <button className="syn-key flex w-full items-center gap-2 pb-1 text-left" onClick={() => update({ sort: col, desc: query.sort === col && !query.desc })}>
                    {col || '""'}{query.sort === col && (query.desc ? <ArrowDown size={12}/> : <ArrowUp size={12}/>)}
                  </button>
                  <input aria-label={col} placeholder={t.filterTree} className="selectable w-full rounded border border-border bg-bg px-1 py-0.5 font-sans font-normal"
                    value={Object.prototype.hasOwnProperty.call(query.filters, col) ? query.filters[col] : ""} onChange={(e) => update({ filters: { ...query.filters, [col]: e.target.value } })}/>
                </th>
              ))}
            </tr></thead>
            <tbody>{page.rows.map(([index, row, cells]) => (
              <tr key={row.id} className="hover:bg-accent-soft" onClick={() => onPick(row)}>
                <td className="border-b border-border px-3 py-1 text-muted"><button>{index}</button></td>
                {cells.map((value, i) => <td key={i} title={value ?? ""} className="max-w-72 truncate border-b border-l border-border px-2 py-1">{value ?? <span className="text-muted">—</span>}</td>)}
              </tr>
            ))}</tbody>
          </table>
          {!busy && !page.total && <p className="p-3 text-muted">{t.noResults}</p>}
        </div>}
        {!catalog && issues && <div className="overflow-auto p-2">
          {issues.length === 0 && <p className="p-2 text-ok">{t.schemaOk}</p>}
          {issues.length === 200 && <p className="p-2 text-muted">{t.firstErrors}</p>}
          {issues.map(({ hit, message, pointer, keyword, constraint }, i) => (
            <button key={i} className="flex w-full items-baseline gap-4 rounded px-2 py-1.5 text-left hover:bg-accent-soft" onClick={() => onPick(hit)}>
              <code className="syn-key w-1/3 shrink-0 truncate">{pointer || "$"}</code>
              <span className="break-all text-danger" title={message}>{t.schemaMessage(keyword, constraint, message)}</span>
            </button>
          ))}
        </div>}
      </section>
    </div>
  );
}
