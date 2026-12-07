import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";

const GAP = 6;
const MARGIN = 8;

interface Props {
  /** The word or button it belongs to. Clicks on it don't count as outside. */
  anchor: HTMLElement;
  onClose: () => void;
  children: ReactNode;
}

/**
 * A small popup above `anchor` (below when there's no room). It closes on a
 * click elsewhere, Escape, scrolling or resizing. Rendered in a portal, so
 * the scrolling message list can't clip it.
 */
export function TranslationPopover({ anchor, onClose, children }: Props) {
  const ref = useRef<HTMLDivElement>(null);

  // After every render: the content, and so the size, may have changed.
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box) return;
    // The first line only, for a word that wraps onto a second one.
    const word = anchor.getClientRects()[0] ?? anchor.getBoundingClientRect();
    const { width, height } = box.getBoundingClientRect();
    const above = word.top - height - GAP;
    const left = word.left + word.width / 2 - width / 2;
    const maxLeft = window.innerWidth - width - MARGIN;
    box.style.top = `${above >= MARGIN ? above : word.bottom + GAP}px`;
    box.style.left = `${Math.max(MARGIN, Math.min(left, maxLeft))}px`;
  });

  useEffect(() => {
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (!ref.current?.contains(target) && !anchor.contains(target)) onClose();
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKey);
    // Scroll events don't bubble, so catch the list's on the way down.
    document.addEventListener("scroll", onClose, true);
    window.addEventListener("resize", onClose);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("scroll", onClose, true);
      window.removeEventListener("resize", onClose);
    };
  }, [anchor, onClose]);

  return createPortal(
    <div
      ref={ref}
      role="status"
      dir="auto"
      className="fixed top-0 left-0 z-40 w-max max-w-64 rounded-md bg-slate-900 px-2.5 py-1.5 text-sm text-white shadow-lg"
    >
      {children}
    </div>,
    document.body,
  );
}
