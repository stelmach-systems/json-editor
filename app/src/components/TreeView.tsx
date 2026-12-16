import { useCallback, useEffect, useRef, useState, type MouseEvent, type PointerEvent } from "react";
import { treeStats, type ViewState, type TreeStats, treePage, nodeKey, nodeText, nodeRow, siblingRange, type DropPosition, type HistoryAction, type TreePage, type Row, type TreeOp } from "../api";
import { ChartColumn, GripVertical, ListFilter, X, ChevronDown, ChevronRight, Plus, Undo2, Redo2, Trash2 } from "lucide-react";
import type { Strings } from "../i18n";
import { viewportQueue } from "../viewportQueue";
import { treeDestination } from "../treeKeys";
import { useVirtual } from "./useVirtual";

const ROW = 24;
export interface EditRequest {
  id: number;
  field: "value" | "key";
  nonce: number;
}

interface Props {
  session: ViewState;
  doc: number;
  reveal: { id: number; passive?: boolean } | null;
  onError: (message: string) => void;
  /** Changes when the document is re-indexed; node ids are only valid within one revision. */
  rev: number;
  editable: boolean;
  selected: number | null;
  /** Starts inline editing of a row, for example from the context menu. */
  editRequest: EditRequest | null;
  onSelect: (row: Row) => void;
  history: { undo: boolean; redo: boolean; run: (direction: HistoryAction) => void } | null;
  onAdd: (row: Row) => void;
  onMenu: (row: Row, nodes: number[], x: number, y: number) => void;
  onEdit: (op: TreeOp) => void;
  t: Strings;
}

interface InlineProps {
  initial: string;
  className: string;
  onCommit: (text: string) => void;
  onCancel: () => void;
}

/** Text field that replaces a key or value while it is being edited. */
function InlineInput({ initial, className, onCommit, onCancel }: InlineProps) {
  const done = useRef(false);
  const finish = (commit: boolean, text: string) => {
    if (done.current) return;
    done.current = true;
    if (commit && text !== initial) onCommit(text);
    else onCancel();
  };
  return (
    <input
      autoFocus
      defaultValue={initial}
      spellCheck={false}
      className={`selectable min-w-24 flex-1 rounded-sm border border-accent bg-bg px-1 outline-none ${className}`}
      onFocus={(e) => e.target.select()}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onBlur={(e) => finish(true, e.target.value)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter" || e.key === "Escape") {
          e.preventDefault();
          const tree = e.currentTarget.closest<HTMLElement>('[role="tree"]');
          finish(e.key === "Enter", e.currentTarget.value);
          tree?.focus({preventScroll:true});
        }
      }}
    />
  );
}

export function TreeView({ session, doc, reveal, rev, editable, selected, editRequest, onSelect, onMenu, onAdd, history, onEdit, onError, t }: Props) {
  const [page, setPage] = useState<(TreePage & {first:number}) | null>(null);
  const [editing, setEditing] = useState<{ id: number; field: "value" | "key"; text: string } | null>(null);
  const [input, setInput] = useState(session.filter ?? "");
  const [view, setView] = useState({ expanded: session.expanded ?? ["@1"], filter: session.filter ?? "" });
  useEffect(() => { session.expanded = view.expanded; session.filter = input; }, [session, view.expanded, input]);
  const [pending, setPending] = useState<number | null>(null);
  const [destination, setDestination] = useState<number | null>(null);
  const v = useVirtual(page?.total ?? 0, ROW);
  const { scrollToRow } = v;
  const [inspecting, setInspecting] = useState(false);
  const [stats, setStats] = useState<TreeStats | null>(null);
  useEffect(() => {
    let ignore = false;
    setStats(null);
    if (!inspecting) return;
    treeStats(doc, rev).then((s) => { if (!ignore) setStats(s); }, (e) => {
      if (!ignore) onError(t.treeErrors[String(e)] ?? String(e));
    });
    return () => { ignore = true; };
  }, [inspecting, doc, rev, t, onError]);
  const [group, setGroup] = useState<number[]>([]);
  const anchor = useRef<Row | null>(null);
  const selectionSeq = useRef(0);
  const [drop, setDrop] = useState<{ id: number; placement: DropPosition } | null>(null);
  const drag = useRef<{ nodes: number[]; origin: number; revision: number } | null>(null);
  const clear = useCallback(() => {
    ++selectionSeq.current;
    setGroup([]);
    anchor.current = null;
    drag.current = null;
    setDrop(null);
  }, []);
  useEffect(clear, [clear, rev, view.filter]);

  const choose = async (row: Row, event: MouseEvent) => {
    const seq = ++selectionSeq.current;
    const base = anchor.current;
    if (!editable || (!event.metaKey && !event.shiftKey) || !base) {
      anchor.current = row;
      setGroup([]);
      onSelect(row);
      return;
    }
    if (base.parent === null || base.parent !== row.parent) {
      onError(t.treeErrors.siblingsOnly);
      return;
    }
    if (view.filter && event.shiftKey) {
      onError(t.clearFilter);
      return;
    }
    try {
      if (event.shiftKey) {
        const ids = await siblingRange(doc, rev, base.id, row.id);
        if (seq !== selectionSeq.current) return;
        setGroup(ids);
        onSelect(row);
      } else {
        const ids = new Set(group.length ? group : [base.id]);
        if (ids.has(row.id)) ids.delete(row.id);
        else ids.add(row.id);
        if (ids.size > 10000) return onError(t.treeErrors.selectionLimit);
        const remaining = Array.from(ids);
        const active = ids.has(row.id) ? row : remaining.length
          ? await nodeRow(doc, rev, remaining[remaining.length - 1]) : row;
        if (seq !== selectionSeq.current) return;
        setGroup(remaining);
        anchor.current = active;
        onSelect(active);
      }
    } catch (e) { onError(t.treeErrors[String(e)] ?? String(e)); }
  };
  const selectionFor = (row: Row) => group.includes(row.id) ? group : [row.id];

  // Pointer capture keeps reordering independent of macOS file drops.
  const destinationAt = (event: PointerEvent<HTMLDivElement>) => {
    const moving = drag.current;
    if (!moving || moving.revision !== rev || Math.abs(event.clientY - moving.origin) < 4) return null;
    const el = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-node]");
    if (!el || !v.ref.current?.contains(el)) return null;
    const id = Number(el.dataset.node);
    if (moving.nodes.includes(id)) return null;
    const box = el.getBoundingClientRect();
    const relative = (event.clientY - box.top) / box.height;
    const placement: DropPosition = el.dataset.container && relative > 0.25 && relative < 0.75
      ? "inside" : relative < 0.5 ? "before" : "after";
    return { id, placement };
  };
  useEffect(() => {
    const cancel = (event: KeyboardEvent) => {
      if (event.key === "Escape" && drag.current) { drag.current = null; setDrop(null); }
    };
    window.addEventListener("keydown", cancel);
    return () => window.removeEventListener("keydown", cancel);
  }, []);


  useEffect(() => {
    setEditing(null);
    // Keep the virtual height while the new revision is loading.
    setPage((old) => old && { ...old, rows: [] });
  }, [rev]);

  useEffect(() => {
    const filter = input.trim();
    if (filter === view.filter) return;
    const timer = window.setTimeout(() => {
      setView((prev) => ({ ...prev, filter }));
      if (v.ref.current) v.ref.current.scrollTop = 0;
    }, filter ? 160 : 0);
    return () => window.clearTimeout(timer);
  }, [input, view.filter, v.ref]);

  useEffect(() => {
    if (!reveal || (reveal.passive && (input || editing || group.length))) return;
    setInput("");
    setView((prev) => ({ ...prev, filter: "" }));
    setPending(reveal.id);
  }, [reveal]);

  const request = useRef(viewportQueue<TreePage>()).current;
  useEffect(() => {
    if (!v.viewport) return;
    return request(() => treePage(doc, rev, view, v.first, v.visible, pending), (next) => {
      setPage({...next, first: v.first});
      if (pending !== null) {
        setView({ expanded: next.expanded, filter: "" });
        setPending(null);
        setDestination(next.target);
      }
    }, (e) => { if (e !== "treeBusy") onError(String(e)); });
  }, [request, doc, rev, view, pending, v.first, v.visible, v.viewport, onError]);

  useEffect(() => {
    if (destination === null || !v.viewport) return;
    scrollToRow(destination);
    setDestination(null);
  }, [destination, scrollToRow, v.viewport]);

  const toggle = (key: string, open: boolean) => {
    if (view.filter) return;
    setView(({ expanded, filter }) => ({
      filter,
      expanded: [...expanded.filter((k) => k !== key && k !== "!" + key), open ? "!" + key : key],
    }));
  };

  const startEdit = useCallback(
    (row: Row, field: "value" | "key") => {
      if (!editable) return;
      if (field === "key") {
        if (row.hasKey) nodeKey(doc, row.id).then(
          (text) => setEditing({ id: row.id, field, text }),
          (e) => onError(String(e)),
        );
        return;
      }
      if (row.childCount !== null) return;
      // The preview may be shortened; edit the full source text.
      nodeText(doc, row.id).then(
        (text) => setEditing({ id: row.id, field, text }),
        (e) => onError(String(e)),
      );
    },
    [doc, editable, onError],
  );

  useEffect(() => {
    if (!editRequest) return;
    const item = page?.rows.find((it) => it.row.id === editRequest.id);
    if (item) startEdit(item.row, editRequest.field);
  }, [editRequest, startEdit]);

  const active = page?.rows.findIndex(it => it.row.id === selected) ?? -1;
  const current = page?.rows[Math.max(0,active)];
  const keyboard = async (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.target !== e.currentTarget || !current || !page || e.metaKey || e.ctrlKey || e.altKey) return;
    const {row, expanded, key} = current;
    const index = page.first + Math.max(0,active);
    const visible = Math.max(1,Math.floor(v.viewport / ROW));
    let target = treeDestination(e.key,index,page.total,visible);
    const select = (item: Row) => { clear(); anchor.current = item; onSelect(item); };
    if (e.key === "ArrowRight" || e.key === "ArrowLeft" || e.key === "Enter") {
      e.preventDefault();
      if (e.key === "Enter" && row.childCount === null) return startEdit(row,"value");
      if (e.key === "ArrowLeft" && (!expanded || !row.childCount || view.filter)) {
        if (row.parent === null) return;
        const parent = page.rows.findIndex(it => it.row.id === row.parent);
        if (parent >= 0) target = page.first + parent;
        else {
          const seq = ++selectionSeq.current;
          try {
            const result = await treePage(doc,rev,view,0,1,row.parent);
            if (seq !== selectionSeq.current || result.target === null) return;
            target = result.target;
          } catch { return; }
        }
      } else if (e.key === "ArrowRight" && expanded && row.childCount) {
        target = index + 1;
      } else {
        if (row.childCount) toggle(key,expanded);
        return;
      }
    } else if (e.key === "F2") {
      e.preventDefault();
      return startEdit(row,row.hasKey ? "key" : "value");
    } else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
      e.preventDefault();
      const bounds = e.currentTarget.getBoundingClientRect();
      return onMenu(row,selectionFor(row),bounds.left + 32,bounds.top + (1+Math.max(0,active))*ROW);
    }
    if (target === null || target >= page.total) return;
    e.preventDefault();
    const item = page.rows[target-page.first];
    if (target < page.first || target >= page.first + visible) scrollToRow(target);
    if (item) return select(item.row);
    const seq = ++selectionSeq.current;
    try {
      const next = await treePage(doc, rev, view, target, 1, null);
      if (seq === selectionSeq.current && next.rows.length) select(next.rows[0].row);
    } catch (error) { if (error !== "treeBusy") onError(String(error)); }
  };

  return (
    <div className="flex h-full flex-col bg-panel">
      <div className="flex h-8 shrink-0 items-center gap-2 border-b border-border px-3 text-xs text-muted focus-within:border-accent">
        <span data-tip={t.treeKeys}><ListFilter size={14} /></span>
        <input className="selectable min-w-0 flex-1 text-text outline-none" spellCheck={false}
          placeholder={t.filterTree} aria-label={t.filterTree} value={input} onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Escape") setInput(""); }} />
        <select aria-label={t.level} data-tip={t.level} className="max-w-14 rounded bg-bg py-0.5"
          value={view.expanded.length === 1 && view.expanded[0].startsWith("@") ? view.expanded[0] : ""}
          onChange={(e) => { setInput(""); setView({ expanded: [e.target.value], filter: "" }); scrollToRow(0); }}>
          <option value="" disabled>↳ …</option>
          {[0,1,2,3,4,5,8,12].map((level) => <option key={level} value={"@" + level}>↳ {level}</option>)}
        </select>
        <button type="button" aria-label={t.statistics} aria-pressed={inspecting} onClick={() => setInspecting(!inspecting)}
          className="rounded p-1 hover:bg-raised hover:text-text aria-pressed:bg-accent-soft aria-pressed:text-accent">
          <ChartColumn size={14} />
        </button>
        {history && (["undo", "redo"] as const).map((action) =>
          <button key={action} type="button" disabled={!history[action]} data-shortcut={action === "undo" ? "⌘Z" : "⇧⌘Z"}
            aria-label={t[action]} className="rounded p-1 hover:bg-raised hover:text-text disabled:opacity-30"
            onClick={() => history.run(action)}>
            {action === "undo" ? <Undo2 size={14} /> : <Redo2 size={14} />}
          </button>)}
        {input && <>
          <span role="status">{page && view.filter === input.trim() ? t.results(page.matches, page.matches) : "…"}</span>
          <button aria-label={t.clearFilter} onClick={() => setInput("")}><X size={14} /></button>
        </>}
      </div>
      {inspecting && <section className="max-h-[42%] shrink-0 overflow-y-auto border-b border-border bg-bg px-3 py-2 text-xs">
        <h3 className="mb-1.5 font-medium">{t.statistics}</h3>
        {stats ? <dl className="grid grid-cols-[repeat(auto-fit,minmax(160px,1fr))] gap-x-5 gap-y-1">
          {(Object.keys(t.stats) as (keyof typeof t.stats)[]).map((key) => (
            <div key={key} className="flex items-center justify-between gap-1">
              <dt className="text-muted">{t.stats[key]}</dt><dd className="font-mono">{stats[key].toLocaleString()}</dd>
            </div>
          ))}
        </dl> : "…"}
        {!!stats?.fields.length && <h4 className="my-2 font-medium">{t.topFields}</h4>}
        {stats?.fields.map(([name, count, bytes, kinds], i) => <div key={i} className="flex items-center gap-2 font-mono">
          <span className="flex-1 truncate" data-tip={name}>{name}</span>
          <span className="truncate text-muted">{["{}", "[]", "str", "123", "true", "false", "null", "?"].filter((_, bit) => kinds & (1 << bit)).join("/")}</span>
          <span>{count.toLocaleString()} ×</span><span>{bytes.toLocaleString()} B</span>
        </div>)}
        {!!stats?.largest.length && <h4 className="my-2 font-medium">{t.largestBranches}</h4>}
        {stats?.largest.map(([node, size]) => <button key={node} className="mr-2 mb-1 rounded bg-panel px-2 py-1 hover:text-accent"
          onClick={() => { setInput(""); setPending(node); setInspecting(false); void nodeRow(doc, rev, node).then(onSelect, () => onError(t.treeBusy)); }}>
          #{node} · {size.toLocaleString()} B
        </button>)}
      </section>}
      {group.length > 1 && <div className="flex h-8 shrink-0 items-center gap-2 border-b border-border bg-accent-soft px-3 text-xs">
        <span className="mr-auto text-accent">{t.selectedCount(group.length)}</span>
        <button aria-label={t.removeGroup(group.length)} className="rounded p-1 text-danger hover:bg-raised"
          onClick={() => onEdit({ op: "remove", nodes: group })}><Trash2 size={14} /></button>
        <button aria-label={t.clearSelection} className="rounded p-1 hover:bg-raised" onClick={clear}><X size={14}/></button>
      </div>}
      <span className="sr-only" id={"tree-keys-"+doc}>{t.treeKeys}</span>
      <div id={"tree-"+doc} ref={v.ref} onScroll={v.onScroll} className="min-h-0 flex-1 overflow-auto font-mono text-[12px]" role="tree"
        aria-multiselectable={editable} tabIndex={0} aria-label={t.treeLabel}
        aria-describedby={"tree-keys-"+doc}
        aria-activedescendant={current && "node-"+doc+"-"+current.row.id}
        onFocus={e => {
          if (e.target === e.currentTarget && current && active < 0) onSelect(current.row);
        }}
        onKeyDown={e => void keyboard(e)}
        onPointerMove={(e) => {
          if (!drag.current) return;
          const el = e.currentTarget;
          const box = el.getBoundingClientRect();
          if (e.clientY < box.top + 16) el.scrollTop -= ROW;
          if (e.clientY > box.bottom - 16) el.scrollTop += ROW;
          setDrop(destinationAt(e));
        }}
        onPointerCancel={() => { drag.current = null; setDrop(null); }}
        onPointerUp={(e) => {
          const target = destinationAt(e);
          const moving = drag.current;
          drag.current = null;
          setDrop(null);
          if (target && moving) onEdit({ op: "move", nodes: moving.nodes, target: target.id, placement: target.placement });
        }}>
      <div className="sticky top-0 overflow-hidden" style={{ height: v.viewport }}>
        {page?.total === 0 && <p className="p-3 text-muted">{t.noResults}</p>}
        {page?.rows.map((it) => {
          const pad = 8 + Math.min(it.depth, 14) * 14;
          const { row } = it;
          const container = row.childCount !== null;
          const isSelected = group.length ? group.includes(row.id) : row.id === selected;
          const marker = drop?.id === row.id ? drop.placement : null;
          const shadow = marker === "before" ? "inset 0 2px var(--accent)" : marker === "after" ?
            "inset 0 -2px var(--accent)" : marker === "inside" ? "inset 0 0 0 2px var(--accent)" : undefined;
          const edit = editing?.id === row.id ? editing : null;
          const valueClass =
            row.kind === "boolean" || row.kind === "null" ? "syn-literal" : row.kind === "invalid" ? "text-danger" : `syn-${row.kind}`;
          return (
            <div
              key={row.id}
              role="treeitem" id={"node-"+doc+"-"+row.id} aria-level={it.depth+1} data-node={row.id} data-container={container ? "yes" : undefined}
              aria-expanded={row.childCount ? it.expanded : undefined}
              aria-selected={isSelected}
              className={`group flex items-center pr-2 whitespace-pre ${it.matched ? "font-semibold" : ""} ${isSelected ? "bg-accent-soft" : "hover:bg-raised"}`}
              style={{ height: ROW, paddingLeft: pad, boxShadow: shadow }}
              onClick={(e) => { v.ref.current?.focus({preventScroll:true}); void choose(row, e); }}
              onDoubleClick={() => container && toggle(it.key, it.expanded)}
              onContextMenu={(e) => {
                e.preventDefault();
                const nodes = selectionFor(row);
                if (nodes.length <= 1) { clear(); anchor.current = row; onSelect(row); }
                onMenu(row, nodes, e.clientX, e.clientY);
              }}
            >
              {editable && <span className="flex w-4 shrink-0">
                {row.parent !== null && !edit && <span data-tip={t.moveHandle}
                  className="cursor-grab touch-none text-muted opacity-0 group-hover:opacity-100 active:cursor-grabbing"
                  onClick={(e) => e.stopPropagation()}
                  onPointerDown={(e) => {
                    if (e.button !== 0 || !v.ref.current) return;
                    e.stopPropagation();
                    e.preventDefault();
                    const nodes = selectionFor(row);
                    if (nodes.length === 1) { clear(); anchor.current = row; onSelect(row); }
                    drag.current = { nodes, origin: e.clientY, revision: rev };
                    v.ref.current.setPointerCapture(e.pointerId);
                  }}><GripVertical size={14}/></span>}
              </span>}
              <button
                type="button"
                tabIndex={-1}
                aria-hidden={!container}
                aria-label={container ? (it.expanded ? t.collapse : t.expand) : undefined}
                disabled={!!view.filter}
                className={`w-4 shrink-0 text-muted ${container ? "" : "invisible"}`}
                onClick={(e) => {
                  e.stopPropagation();
                  toggle(it.key, it.expanded);
                }}
              >
                {it.expanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
              </button>
              {edit?.field === "key" ? (
                <InlineInput
                  initial={edit.text}
                  className="syn-key"
                  onCancel={() => setEditing(null)}
                  onCommit={(name) => {
                    setEditing(null);
                    onEdit({ op: "renameKey", node: row.id, name });
                  }}
                />
              ) : (
                row.label !== null && (
                  <span
                    className="syn-key"
                    onDoubleClick={(e) => {
                      if (editable && row.hasKey) {
                        e.stopPropagation();
                        startEdit(row, "key");
                      }
                    }}
                  >
                    {row.label}
                  </span>
                )
              )}
              {row.label !== null && <span className="syn-punct">: </span>}
              {container ? (
                <span className="shrink-0 text-muted">
                  {row.kind === "array" ? "[ " : "{ "}
                  {t.items(row.childCount ?? 0)}
                  {row.kind === "array" ? " ]" : " }"}
                </span>
              ) : edit?.field === "value" ? (
                <InlineInput
                  initial={edit.text}
                  className={valueClass}
                  onCancel={() => setEditing(null)}
                  onCommit={(text) => {
                    setEditing(null);
                    onEdit({ op: "setValue", node: row.id, text });
                  }}
                />
              ) : (
                <span
                  className={valueClass}
                  onDoubleClick={(e) => {
                    if (editable) {
                      e.stopPropagation();
                      startEdit(row, "value");
                    }
                  }}
                >
                  {row.preview}
                </span>
              )}
              {container && row.preview && <span className="ml-2 truncate text-muted">{row.preview}</span>}
              {editable && container && !edit && <button type="button"
                tabIndex={isSelected ? 0 : -1} aria-label={row.kind === "object" ? t.addField : t.addItem}
                className="ml-auto shrink-0 rounded p-0.5 text-muted hover:bg-accent-soft hover:text-accent focus-visible:opacity-100 group-hover:opacity-100"
                onClick={(e) => { e.stopPropagation(); onAdd(row); }}><Plus size={14} /></button>}
            </div>
          );
        })}
      </div>
      <div style={{ height: Math.max(0, v.spacer - v.viewport) }} />
      </div>
    </div>
  );
}
