import { useEffect, useLayoutEffect, useRef, useState } from "react";

export type MenuEntry = { label: string; run: () => void; danger?: boolean; disabled?: boolean } | "separator";

interface Props {
  x: number;
  y: number;
  entries: MenuEntry[];
  onClose: () => void;
}

/** Menu at the pointer; closes on choice, outside click, scroll or Escape. */
export function ContextMenu({ x, y, entries, onClose }: Props) {
  const ref = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState({ left: x, top: y });

  useLayoutEffect(() => {
    const previous = document.activeElement;
    ref.current?.querySelector<HTMLButtonElement>("button:enabled")?.focus();
    return () => { if (previous instanceof HTMLElement) previous.focus({preventScroll:true}); };
  }, []);

  // Keep the menu inside the window.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const { width, height } = el.getBoundingClientRect();
    setPos({
      left: Math.max(4, Math.min(x, window.innerWidth - width - 4)),
      top: Math.max(4, Math.min(y, window.innerHeight - height - 4)),
    });
  }, [x, y]);

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) onClose();
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("mousedown", onDown, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("wheel", onClose, true);
    window.addEventListener("blur", onClose);
    return () => {
      window.removeEventListener("mousedown", onDown, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("wheel", onClose, true);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);

  return (
    <div
      ref={ref}
      role="menu"
      onKeyDown={e => {
        if (!["ArrowDown","ArrowUp","Home","End","Tab"].includes(e.key)) return;
        e.preventDefault();
        const items = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>("button:enabled"));
        const i = items.indexOf(document.activeElement as HTMLButtonElement);
        const delta = e.key === "ArrowUp" || e.shiftKey ? -1 : 1;
        items[e.key === "Home" ? 0 : e.key === "End" ? items.length-1 : (i+delta+items.length)%items.length]?.focus();
      }}
      className="fixed z-50 min-w-48 rounded-lg border border-border bg-raised py-1 text-[12px] shadow-xl"
      style={pos}
      onContextMenu={(e) => e.preventDefault()}
    >
      {entries.map((entry, i) =>
        entry === "separator" ? (
          <div key={i} className="my-1 h-px bg-border" />
        ) : (
          <button
            key={i}
            type="button"
            role="menuitem"
            disabled={entry.disabled}
            className={`block w-full px-3 py-1 text-left hover:bg-accent-soft disabled:pointer-events-none disabled:opacity-40 ${entry.danger ? "text-danger" : "text-text"}`}
            onClick={() => {
              onClose();
              entry.run();
            }}
          >
            {entry.label}
          </button>
        ),
      )}
    </div>
  );
}
