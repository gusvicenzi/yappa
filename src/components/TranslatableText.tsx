import type { MouseEvent } from "react";
import type { WordRange } from "../lib/translations";

/** Letters and digits, joined by apostrophes or hyphens: "don't", "l'acqua", "well-known". */
const WORD = /[\p{L}\p{M}\p{N}]+(?:['’‑-][\p{L}\p{M}\p{N}]+)*/gu;

interface Props {
  text: string;
  onWordClick: (range: WordRange, word: HTMLElement) => void;
}

/**
 * Text whose words can be clicked. The words are spans, not buttons: buttons
 * would add dozens of tab stops, and take keyboard focus from push-to-talk.
 */
export function TranslatableText({ text, onWordClick }: Props) {
  function onClick(e: MouseEvent<HTMLElement>, start: number, end: number) {
    // The end of a drag (or double-click) that selected text to copy.
    if (window.getSelection()?.isCollapsed === false) return;
    onWordClick({ start, end }, e.currentTarget);
  }

  const parts = [];
  let last = 0;
  for (const match of text.matchAll(WORD)) {
    const word = match[0];
    if (!/\p{L}/u.test(word)) continue; // a number
    const start = match.index;
    const end = start + word.length;
    parts.push(
      text.slice(last, start),
      <span
        key={start}
        onClick={(e) => onClick(e, start, end)}
        className="cursor-pointer rounded-sm hover:bg-indigo-100"
      >
        {word}
      </span>,
    );
    last = end;
  }
  parts.push(text.slice(last));
  return <span>{parts}</span>;
}
