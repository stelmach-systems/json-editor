import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { createPortal } from "react-dom";

/** One overlay outside scrolling toolbars, including disabled controls. */
export function Tooltips() {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const bubble = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let timer: number | undefined;
    let current: HTMLElement | null = null;
    const find = (target: EventTarget | null) =>
      target instanceof Element ? target.closest<HTMLElement>("[data-tip],button[aria-label]") : null;
    const hide = () => {
      if (!current) return;
      clearTimeout(timer);
      current = null;
      setAnchor(null);
    };
    const show = (event: PointerEvent | FocusEvent) => {
      const next = find(event.target);
      if (!next || next === current) return;
      if (event instanceof FocusEvent && !next.matches(":focus-visible")) return;
      hide();
      current = next;
      timer = window.setTimeout(() => {
        if (next.isConnected && current === next) setAnchor(next);
      }, event instanceof FocusEvent ? 120 : 320);
    };
    const leave = (event: PointerEvent | FocusEvent) => {
      if (find(event.target) === current && find(event.relatedTarget) !== current) hide();
    };
    const controller = new AbortController();
    const options = { capture: true, signal: controller.signal };
    document.addEventListener("pointerover", show, options);
    document.addEventListener("pointerout", leave, options);
    document.addEventListener("focusin", show, options);
    document.addEventListener("focusout", leave, options);
    for (const type of ["pointerdown", "keydown", "scroll", "resize", "blur"]) {
      window.addEventListener(type, hide, options);
    }
    return () => { controller.abort(); clearTimeout(timer); };
  }, []);

  useLayoutEffect(() => {
    const tip = bubble.current;
    if (!tip || !anchor) return;
    const { left, width, top, bottom } = anchor.getBoundingClientRect();
    const x = Math.max(8, Math.min(innerWidth - tip.offsetWidth - 8, left + (width - tip.offsetWidth) / 2));
    const y = bottom + tip.offsetHeight + 14 < innerHeight ? bottom + 7 : top - tip.offsetHeight - 7;
    tip.style.left = Math.round(x) + "px";
    tip.style.top = Math.max(8, Math.round(y)) + "px";
    const observer = new MutationObserver(() => {
      if (!anchor.isConnected || !anchor.getClientRects().length) setAnchor(null);
    });
    observer.observe(document.body, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, [anchor]);

  useLayoutEffect(() => {
    if (!anchor || !bubble.current) return;
    const old = anchor.getAttribute("aria-describedby");
    const id = "control-tooltip";
    anchor.setAttribute("aria-describedby", old ? old + " " + id : id);
    return () => {
      if (old) anchor.setAttribute("aria-describedby",old);
      else anchor.removeAttribute("aria-describedby");
    };
  },[anchor]);

  const label = anchor?.dataset.tip || anchor?.getAttribute("aria-label");
  if (!anchor || !label) return null;
  const tip = (
    <div ref={bubble} id="control-tooltip" role="tooltip"
      className="pointer-events-none fixed z-[100] flex max-w-[min(320px,90vw)] items-center gap-2 rounded-md border border-border bg-text px-2.5 py-1.5 text-xs leading-4 text-bg shadow-lg">
      <span className="break-words">{label}</span>
      {anchor.dataset.shortcut && <kbd className="shrink-0 rounded bg-bg/15 px-1 font-sans tracking-wide">{anchor.dataset.shortcut}</kbd>}
    </div>
  );
  // A modal dialog lives in the browser top layer above the rest of the UI.
  const modal = anchor.closest("dialog[open]");
  return modal ? createPortal(tip, modal) : tip;
}
