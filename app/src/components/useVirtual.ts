import { useCallback, useLayoutEffect, useRef, useState } from "react";

/**
 * WebKit stops laying out elements taller than a few tens of millions of
 * pixels, and a 100 MB file has millions of rows. Past this height the
 * scrollbar position is mapped proportionally onto the rows instead.
 */
const MAX_SCROLL_HEIGHT = 8_000_000;

export interface Virtual {
  ref: React.RefObject<HTMLDivElement | null>;
  onScroll: () => void;
  /** Index of the first row to draw. */
  first: number;
  /** Number of rows that fit in the viewport (plus one partial row). */
  visible: number;
  /** Height of the element that gives the scrollbar its range. */
  spacer: number;
  viewport: number;
  scrollToRow: (row: number) => void;
}

/** Fixed-row-height windowing: only the rows in view exist in the DOM. */
export function useVirtual(count: number, rowHeight: number): Virtual {
  const ref = useRef<HTMLDivElement | null>(null);
  const [viewport, setViewport] = useState(0);
  const [scrollTop, setScrollTop] = useState(0);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setViewport(el.clientHeight);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  // In very tall trees one physical scrollbar pixel can cover many rows.
  // Remember the exact keyboard destination until the user actually scrolls.
  const [exact, setExact] = useState<{ top: number; first: number; count: number } | null>(null);
  const onScroll = useCallback(() => {
    if (!ref.current) return;
    const top = ref.current.scrollTop;
    setExact(old => old?.top === top ? old : null);
    setScrollTop(top);
  }, []);

  const visible = Math.ceil(viewport / rowHeight) + 1;
  const natural = count * rowHeight;
  const spacer = Math.min(natural, MAX_SCROLL_HEIGHT);
  const maxScroll = Math.max(1, spacer - viewport);
  const maxFirst = Math.max(0, count - Math.floor(viewport / rowHeight));
  const first = exact?.count === count ? Math.min(maxFirst, exact.first) :
    natural <= MAX_SCROLL_HEIGHT
      ? Math.min(maxFirst, scrollTop >= maxScroll - 0.5 ? maxFirst : Math.max(0, Math.floor(scrollTop / rowHeight)))
      : Math.min(maxFirst, Math.max(0, Math.round((scrollTop / maxScroll) * maxFirst)));

  const scrollToRow = useCallback(
    (row: number) => {
      const el = ref.current;
      if (!el) return;
      // Leave a few rows of context above the target.
      const target = Math.max(0, Math.min(maxFirst, row - 3));
      el.scrollTop =
        natural <= MAX_SCROLL_HEIGHT ? target * rowHeight : (target / Math.max(1, maxFirst)) * maxScroll;
      setScrollTop(el.scrollTop);
      setExact({top: el.scrollTop, first: target, count});
    },
    [maxFirst, maxScroll, natural, rowHeight, count],
  );

  return { ref, onScroll, first, visible, spacer, viewport, scrollToRow };
}
