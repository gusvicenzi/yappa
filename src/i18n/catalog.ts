import type { ModelStatus } from "../lib/ipc";
import ptBR from "./catalog/pt-BR.json";
import { uiLanguage } from ".";

/**
 * Translations of text that comes from Rust: model descriptions, license
 * summaries and the starter mistakes of each practice language. English is
 * the Rust text itself, so it has no file. A missing entry falls back to the
 * Rust text; the Rust test `every_catalog_has_every_rust_text` keeps the
 * files complete.
 */
interface Catalog {
  models: Record<string, string>;
  licenses: Record<string, string>;
  mistakes: Record<string, Record<string, string>>;
}

const CATALOGS: Partial<Record<string, Catalog>> = { "pt-BR": ptBR };

function catalog(): Catalog | undefined {
  return CATALOGS[uiLanguage()];
}

/** The model's description in the interface language. */
export function modelDescription(m: Pick<ModelStatus, "id" | "description">): string {
  return catalog()?.models[m.id] ?? m.description;
}

/** The license's plain-language summary in the interface language. */
export function licenseSummary(l: { id: string; summary: string }): string {
  return catalog()?.licenses[l.id] ?? l.summary;
}

/**
 * A mistake pattern's description in the interface language, when `key` is
 * one of `targetLang`'s starter mistakes. Keys the model made up keep the
 * description it wrote.
 */
export function mistakeDescription(targetLang: string, key: string, description: string): string {
  return catalog()?.mistakes[targetLang]?.[key] ?? description;
}
