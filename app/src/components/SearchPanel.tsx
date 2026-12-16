import { useModal } from "./useModal";
import { useEffect, useRef, useState } from "react";
import { search, type Hit, type SearchArea, type Scope, type SearchResult } from "../api";
import type { Strings } from "../i18n";
import { Button } from "./ui";

const DEBOUNCE_MS = 120;

interface Props {
  doc: number;
  area: SearchArea | null;
  t: Strings;
  onPick: (hit: Hit) => void;
  /** Opens everything a JSONPath query selects as a new document. */
  onExtract: (query: string) => void;
  onClose: () => void;
}

/** Quick open for elements: text search over keys and values, or JSONPath. */
export function SearchPanel({ doc, area, t, onPick, onExtract, onClose }: Props) {
  const modal = useModal<HTMLDivElement>();
  const [query, setQuery] = useState("");
  const [scope, setScope] = useState<Scope>("auto");
  const [restricted, setRestricted] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const path = scope === "auto" && /^(?:[$./]|data[.[])/.test(query.trimStart());
  const range = restricted && !path && scope !== "paths" ? area : null;
  const [result, setResult] = useState<SearchResult | null>(null);
  const [index, setIndex] = useState(0);
  const list = useRef<HTMLDivElement | null>(null);
  const request = useRef(0);

  useEffect(() => {
    const id = ++request.current;
    setResult(null);
    if ((scope === "auto" ? query.trim() : query) === "") return;
    const timer = window.setTimeout(() => {
      search(doc, query, scope, range).then(
        (r) => {
          if (id === request.current) {
            setResult(r);
            setIndex(0);
          }
        },
        () => {
          if (id === request.current) setResult({ mode: "text", hits: [], total: 0, error: t.searchFailed });
        },
      );
    }, DEBOUNCE_MS);
    return () => { ++request.current; window.clearTimeout(timer); };
  }, [doc, query, scope, range, t]);

  useEffect(() => {
    list.current?.children[index]?.scrollIntoView({ block: "nearest" });
  }, [index]);

  const hits = result?.hits ?? [];
  const pick = (hit: Hit | undefined) => {
    if (!hit) return;
    onClose();
    onPick(hit);
  };

  return (
    <div className="fixed inset-0 z-40 flex justify-center bg-black/25 pt-20" onMouseDown={onClose}>
      <div
        ref={modal} tabIndex={-1} aria-modal="true" role="dialog"
        onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}
        aria-label={t.goTo}
        className="flex h-fit max-h-[70vh] w-[680px] max-w-[92vw] flex-col overflow-hidden rounded-xl border border-border bg-raised shadow-2xl"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <input
          ref={input}
          autoFocus role="combobox" aria-label={t.goTo} aria-autocomplete="list"
          aria-expanded={hits.length > 0} aria-controls={hits.length ? "SearchPanel-list" : undefined}
          aria-activedescendant={hits[index] ? "SearchPanel-"+index : undefined}
          value={query}
          spellCheck={false}
          placeholder={scope === "auto" ? t.searchPlaceholder : t.scopeTips[scope]}
          className="selectable w-full border-b border-border bg-transparent px-4 py-3 font-mono text-[13px] text-text outline-none placeholder:font-sans placeholder:text-muted"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setIndex((i) => Math.max(0, Math.min(i + 1, hits.length - 1)));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setIndex((i) => Math.max(i - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              pick(hits[index]);
            }
          }}
        />
        <div className="flex items-center gap-1 border-b border-border bg-panel px-3 py-1.5 text-xs">
          {(["auto", "all", "keys", "values", "paths"] as const).map((id) => (
            <button type="button" key={id} aria-pressed={scope === id} data-tip={t.scopeTips[id]}
              className={scope === id ? "rounded-md bg-accent-soft px-2.5 py-1 font-medium text-text" : "rounded-md px-2.5 py-1 text-muted hover:bg-raised hover:text-text"}
              onClick={() => { setScope(id); input.current?.focus(); }}>
              {t.scopeLabels[id]}
            </button>
          ))}
          <label className="ml-auto flex items-center gap-1.5 text-muted has-disabled:opacity-60"
            data-tip={path ? t.pathGlobal : !area ? t.selectFirst : undefined}>
            <input type="checkbox" className="accent-accent" disabled={!area || path || scope === "paths"} checked={!!range}
              onChange={(e) => { setRestricted(e.target.checked); input.current?.focus(); }} />
            {area && "node" in area ? t.inBranch : t.inSelection}
          </label>
        </div>
        {result === null ? (
          <div className="px-4 py-3 text-[12px] leading-5 text-muted">{scope === "auto" ? t.searchHint : scope === "paths" ? t.searchPaths : t.literalHint}</div>
        ) : result.error ? (
          <div className="px-4 py-3 font-mono text-[12px] text-danger">{result.error === "queryLimit" ? t.queryLimit : result.error}</div>
        ) : hits.length === 0 ? (
          <div className="px-4 py-3 text-muted">{t.noResults}</div>
        ) : (
          <div ref={list} className="min-h-0 flex-1 overflow-auto py-1 font-mono text-[12px]" id="SearchPanel-list" aria-label={t.goTo} role="listbox">
            {hits.map((hit, i) => (
              <div
                key={`${i}-${hit.id}-${hit.inKey ? "k" : "v"}`}
                id={"SearchPanel-"+i} role="option"
                aria-selected={i === index}
                className={`flex items-baseline gap-3 px-4 py-1 whitespace-nowrap ${i === index ? "bg-accent-soft" : ""}`}
                onMouseMove={() => setIndex(i)}
                onClick={() => pick(hit)}
              >
                <span className={`min-w-0 shrink truncate ${hit.inKey ? "syn-key" : "text-text"}`}>{hit.path}</span>
                <span className="min-w-0 flex-1 truncate text-right text-muted">{hit.preview}</span>
              </div>
            ))}
          </div>
        )}
        {result && !result.error && hits.length > 0 && (
          <div className="flex items-center justify-between border-t border-border px-4 py-1.5 text-[12px] text-muted">
            <span>{t.results(hits.length, result.total)}</span>
            {result.mode === "path" && (
              <Button
                onClick={() => {
                  onClose();
                  onExtract(query);
                }}
              >
                {t.openInTab}
              </Button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
