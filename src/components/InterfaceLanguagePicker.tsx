import { UI_LANGUAGES, useMessages, type UiLanguagePref } from "../i18n";

/** "Interface language" select, in setup and Settings → General (M15). */
export function InterfaceLanguagePicker({
  value,
  onChange,
}: {
  value: UiLanguagePref;
  onChange: (pref: UiLanguagePref) => void;
}) {
  const t = useMessages().common;
  return (
    <label className="block space-y-1 text-sm">
      <span className="font-medium">{t.interfaceLanguage}</span>
      <select
        value={value}
        onChange={(e) => onChange(e.target.value as UiLanguagePref)}
        className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
      >
        <option value="system">{t.sameAsComputer}</option>
        {UI_LANGUAGES.map((l) => (
          <option key={l.code} value={l.code} lang={l.code}>
            {l.name}
          </option>
        ))}
      </select>
      <span className="block text-xs text-slate-500">{t.interfaceLanguageHint}</span>
    </label>
  );
}
