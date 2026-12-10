import { capitalize, languageName, uiLanguage, type UiLanguage } from "../i18n";
import type { ModelStatus, SupportedLanguage } from "./ipc";

// Native-language choices. Codes must match `tutor/language.rs::display_name`
// on the Rust side so the tutor prompt can name the learner's language.
const NATIVE_LANGUAGE_CODES = [
  "ar",
  "zh",
  "nl",
  "en",
  "fr",
  "de",
  "hi",
  "id",
  "it",
  "ja",
  "ko",
  "pl",
  "pt",
  "ru",
  "es",
  "tr",
  "uk",
  "vi",
];

/**
 * The native-language picker's options, named and sorted in the interface
 * language, after "und" (prefer not to say).
 */
export function nativeLanguageOptions(
  preferNotToSay: string,
  lang: UiLanguage = uiLanguage(),
): { code: string; name: string }[] {
  const named = NATIVE_LANGUAGE_CODES.map((code) => ({
    code,
    name: capitalize(languageName(code, lang) ?? code, lang),
  })).sort((a, b) => a.name.localeCompare(b.name, lang));
  return [{ code: "und", name: preferNotToSay }, ...named];
}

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
