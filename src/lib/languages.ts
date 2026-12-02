import type { ModelStatus, SupportedLanguage } from "./ipc";

// Native-language choices. Codes must match `tutor/language.rs::display_name`
// on the Rust side so the tutor prompt can name the learner's language.

export const NATIVE_LANGUAGES: { code: string; name: string }[] = [
  { code: "und", name: "Prefer not to say" },
  { code: "ar", name: "Arabic" },
  { code: "zh", name: "Chinese" },
  { code: "nl", name: "Dutch" },
  { code: "en", name: "English" },
  { code: "fr", name: "French" },
  { code: "de", name: "German" },
  { code: "hi", name: "Hindi" },
  { code: "id", name: "Indonesian" },
  { code: "it", name: "Italian" },
  { code: "ja", name: "Japanese" },
  { code: "ko", name: "Korean" },
  { code: "pl", name: "Polish" },
  { code: "pt", name: "Portuguese" },
  { code: "ru", name: "Russian" },
  { code: "es", name: "Spanish" },
  { code: "tr", name: "Turkish" },
  { code: "uk", name: "Ukrainian" },
  { code: "vi", name: "Vietnamese" },
];

export const CEFR_DESCRIPTIONS: Record<string, string> = {
  A1: "A1 · Beginner",
  A2: "A2 · Elementary",
  B1: "B1 · Intermediate",
  B2: "B2 · Upper intermediate",
  C1: "C1 · Advanced",
  C2: "C2 · Proficient",
};

/** A learner language joined with what the UI shows for it. */
export interface LanguageView {
  code: string;
  name: string;
  nativeName: string;
  flag: string;
}

/**
 * UI data for a target language code from `list_languages`. A code with no
 * pack (an old row, a pack removed later) still renders, with its code as
 * the name and the badge fallback instead of a flag.
 */
export function languageView(supported: SupportedLanguage[], code: string): LanguageView {
  const pack = supported.find((l) => l.code === code);
  return pack ?? { code, name: code.toUpperCase(), nativeName: code.toUpperCase(), flag: "" };
}

/** Does model `m` handle language `code` ("pt-BR" matches a "pt" model)? */
export function supportsLanguage(m: ModelStatus, code: string): boolean {
  const primary = code.split("-")[0];
  return m.languages.some((l) => l === "*" || l === code || l === primary);
}
