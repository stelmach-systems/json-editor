import { useModal } from "./useModal";
import { useEffect, useMemo, useRef, useState } from "react";
import type { Strings } from "../i18n";

export interface Command {
  id: string;
  label: string;
  shortcut?: string;
  disabled?: boolean;
  run: () => void;
}

/** Every character of `query` must appear in `label`, in order. */
function score(label: string, query: string): number | null {
  const text = label.toLowerCase();
  let at = -1;
  let gaps = 0;
  for (const ch of query.toLowerCase()) {
    if (ch === " ") continue;
    const next = text.indexOf(ch, at + 1);
    if (next < 0) return null;
    gaps += next - at - 1;
    at = next;
  }
  return gaps;
}

interface Props {
  commands: Command[];
  onClose: () => void;
  t: Strings;
}

export function CommandPalette({ commands, onClose, t }: Props) {
  const modal = useModal<HTMLDivElement>();
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const list = useRef<HTMLDivElement | null>(null);

  const matches = useMemo(() => {
    const scored = commands
      .filter((c) => !c.disabled)
      .map((c) => ({ c, s: score(c.label, query) }))
      .filter((m): m is { c: Command; s: number } => m.s !== null);
    // Stable sort keeps the declared order among equally good matches.
    return scored.sort((a, b) => a.s - b.s).map((m) => m.c);
  }, [commands, query]);

  useEffect(() => setIndex(0), [query]);
  useEffect(() => {
    list.current?.children[index]?.scrollIntoView({ block: "nearest" });
  }, [index]);

  const choose = (command: Command | undefined) => {
    if (!command) return;
    onClose();
    command.run();
  };

  return (
    <div className="fixed inset-0 z-40 flex justify-center bg-black/25 pt-24" onMouseDown={onClose}>
      <div
        ref={modal} tabIndex={-1} aria-modal="true" role="dialog"
        aria-label={t.commandPalette}
        className="h-fit w-[520px] max-w-[90vw] overflow-hidden rounded-xl border border-border bg-raised shadow-2xl"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <input
          autoFocus role="combobox" aria-label={t.commandPalette} aria-autocomplete="list"
          aria-expanded={matches.length > 0} aria-controls={matches.length ? "CommandPalette-list" : undefined}
          aria-activedescendant={matches[index] ? "CommandPalette-"+index : undefined}
          value={query}
          placeholder={t.searchCommands}
          className="selectable w-full border-b border-border bg-transparent px-4 py-3 text-[14px] text-text outline-none placeholder:text-muted"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setIndex((i) => Math.max(0, Math.min(i + 1, matches.length - 1)));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setIndex((i) => Math.max(i - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              choose(matches[index]);
            } else if (e.key === "Escape") {
              e.preventDefault();
              onClose();
            }
          }}
        />
        <div ref={list} className="max-h-80 overflow-auto py-1" id="CommandPalette-list" aria-label={t.commandPalette} role="listbox">
          {matches.map((c, i) => (
            <div
              key={c.id}
              id={"CommandPalette-"+i} role="option"
              aria-selected={i === index}
              className={`flex items-center justify-between px-4 py-1.5 text-[13px] ${i === index ? "bg-accent-soft" : ""}`}
              onMouseMove={() => setIndex(i)}
              onClick={() => choose(c)}
            >
              <span>{c.label}</span>
              {c.shortcut && <span className="font-mono text-[11px] text-muted">{c.shortcut}</span>}
            </div>
          ))}
          {matches.length === 0 && <div className="px-4 py-3 text-muted">{t.noCommands}</div>}
        </div>
      </div>
    </div>
  );
}
