import { locale } from "../i18n";

/** "2.2 MB", "488 MB", "1.53 GB" (decimal units, like Finder), with the
 *  interface language's decimal sign ("1,53 GB"). */
export function formatBytes(bytes: number): string {
  const n = (value: number, digits: number) =>
    value.toLocaleString(locale(), {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    });
  if (bytes >= 1e9) return `${n(bytes / 1e9, 2)} GB`;
  const mb = bytes / 1e6;
  if (mb >= 10) return `${n(mb, 0)} MB`;
  if (mb >= 0.1) return `${n(mb, 1)} MB`;
  return bytes === 0 ? "0 MB" : `< ${n(0.1, 1)} MB`;
}
