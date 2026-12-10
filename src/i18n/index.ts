// The interface language (M15). Every text the learner reads lives in one
// typed file per language: `en.tsx` defines the shape, and the others must
// match it, so a missing text fails `yarn typecheck`.
//
// Components read texts with `useMessages()`, which re-renders them when the
// language changes. Code outside components (toasts, `errorMessage`) uses
// `messages()`, which reads the language in use at that moment.

import { useSyncExternalStore } from "react";
import { en, type Messages } from "./en";
import { ptBR } from "./pt-BR";

export type { Messages };

/** A language the interface is translated into (Rust `locale::UiLanguage`). */
export type UiLanguage = "en" | "pt-BR";

/** The setting (Rust `settings::UiLanguagePref`): "system" follows the computer. */
export type UiLanguagePref = "system" | UiLanguage;

/** Listed in each language's own name, so anyone can find theirs. */
export const UI_LANGUAGES: { code: UiLanguage; name: string }[] = [
  { code: "en", name: "English" },
  { code: "pt-BR", name: "Português (Brasil)" },
];

const BY_LANGUAGE: Record<UiLanguage, Messages> = { en, "pt-BR": ptBR };

let current: UiLanguage = "en";
const listeners = new Set<() => void>();

/** Switch the interface language. Everything using `useMessages` re-renders. */
export function setUiLanguage(lang: UiLanguage) {
  if (lang === current) return;
  current = lang;
  document.documentElement.lang = lang;
  for (const l of listeners) l();
}

/** The language for `pref`, given the computer's (`get_system_language`). */
export function resolveUiLanguage(pref: UiLanguagePref, system: UiLanguage): UiLanguage {
  return pref === "system" ? system : pref;
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function uiLanguage(): UiLanguage {
  return current;
}

/** Texts in the current language, for code outside components. */
export function messages(): Messages {
  return BY_LANGUAGE[current];
}

/** The current interface language; re-renders the component when it changes. */
export function useUiLanguage(): UiLanguage {
  return useSyncExternalStore(subscribe, uiLanguage);
}

/** Texts in the current language; re-renders the component when it changes. */
export function useMessages(): Messages {
  return BY_LANGUAGE[useUiLanguage()];
}

/**
 * A language's name in the interface language, from the browser's own data
 * ("Portuguese", "português"). Region subtags are dropped: "pt-BR" is just
 * Portuguese. Lowercase in languages that write it so inside a sentence; use
 * `capitalize` for a label on its own. `null` when the browser doesn't know it.
 */
export function languageName(code: string, lang: UiLanguage = current): string | null {
  const primary = code.split("-")[0];
  try {
    const name = new Intl.DisplayNames([lang], { type: "language" }).of(primary);
    return name && name !== primary ? name : null;
  } catch {
    return null;
  }
}

/** "português" → "Português", for a name shown on its own. */
export function capitalize(text: string, lang: UiLanguage = current): string {
  return text.charAt(0).toLocaleUpperCase(lang) + text.slice(1);
}

/** Dates, times and numbers follow the interface language. */
export function locale(): string {
  return current;
}
