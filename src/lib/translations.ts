import { api } from "./ipc";

/** A word in a message, as string offsets. */
export interface WordRange {
  start: number;
  end: number;
}

/** Translations fetched since the app started, so reopening one is instant. */
const cache = new Map<string, string>();

const keyOf = (nativeLang: string, messageId: string, word?: WordRange) =>
  `${nativeLang}:${messageId}:${word ? word.start : "all"}`;

/** The translation of a message, or of one word of it, if already fetched. */
export function cachedTranslation(nativeLang: string, messageId: string, word?: WordRange) {
  return cache.get(keyOf(nativeLang, messageId, word));
}

/** Resolves with null when a turn started meanwhile and took the model. */
export async function fetchTranslation(
  nativeLang: string,
  messageId: string,
  word?: WordRange,
): Promise<string | null> {
  const text = word
    ? await api.translateWord(messageId, word.start, word.end)
    : await api.translateMessage(messageId);
  if (text !== null) cache.set(keyOf(nativeLang, messageId, word), text);
  return text;
}
