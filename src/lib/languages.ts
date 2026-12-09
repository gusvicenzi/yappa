import { capitalize, languageName, uiLanguage, type UiLanguage } from "../i18n";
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
  /** In the interface language, as a label: "Portuguese", "Português". */
  name: string;
  /** In the interface language, inside a sentence: "português". */
  inSentence: string;
  nativeName: string;
  flag: string;
}

/**
 * UI data for a target language code from `list_languages`, named in the
 * current interface language. A code with no pack (an old row, a pack
 * removed later) still renders, with its code as the name and the badge
 * fallback instead of a flag.
 */
export function languageView(
  supported: SupportedLanguage[],
  code: string,
  lang: UiLanguage = uiLanguage(),
): LanguageView {
  const pack = supported.find((l) => l.code === code);
  if (!pack) {
    const upper = code.toUpperCase();
    return { code, name: upper, inSentence: upper, nativeName: upper, flag: "" };
  }
  const inSentence = languageName(code, lang) ?? pack.name;
  return { ...pack, name: capitalize(inSentence, lang), inSentence };
}

/** Does model `m` handle language `code` ("pt-BR" matches a "pt" model)? */
export function supportsLanguage(m: ModelStatus, code: string): boolean {
  const primary = code.split("-")[0];
  return m.languages.some((l) => l === "*" || l === code || l === primary);
}
