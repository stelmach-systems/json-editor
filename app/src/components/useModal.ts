import { useLayoutEffect, useRef, useState } from "react";

/** Keyboard scope for overlays that cannot use the browser's top layer. */
export function useModal<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [previous] = useState(() => document.activeElement);
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box) return;
    const top = () => {
      const dialogs = document.querySelectorAll('[aria-modal="true"]');
      return dialogs[dialogs.length-1] === box && !document.querySelector("dialog[open]");
    };
    const controls = () => Array.from(box.querySelectorAll<HTMLElement>(
      'input,select,button,textarea,a[href],[tabindex]'
    )).filter(el => el.tabIndex >= 0 && !el.matches(":disabled") && el.getClientRects().length);
    const contain = () => {
      if (top() && !box.contains(document.activeElement)) (controls()[0] ?? box).focus();
    };
    const move = (e: KeyboardEvent) => {
      if (e.key !== "Tab" || !top()) return;
      e.preventDefault();
      const items = controls();
      const index = items.indexOf(document.activeElement as HTMLElement);
      const next = index < 0 ? (e.shiftKey ? items.length-1 : 0) : (index + (e.shiftKey ? -1 : 1) + items.length) % items.length;
      (items[next] ?? box).focus();
    };
    document.addEventListener("keydown",move,true);
    document.addEventListener("focusin",contain);
    contain();
    return () => {
      document.removeEventListener("keydown",move,true);
      document.removeEventListener("focusin",contain);
      if (previous instanceof HTMLElement && previous.isConnected) previous.focus({preventScroll:true});
    };
  },[previous]);
  return ref;
}
