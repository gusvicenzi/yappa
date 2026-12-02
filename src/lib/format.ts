/** "2.2 MB", "488 MB", "1.53 GB" (decimal units, like Finder). */
export function formatBytes(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(2)} GB`;
  const mb = bytes / 1e6;
  if (mb >= 10) return `${Math.round(mb)} MB`;
  if (mb >= 0.1) return `${mb.toFixed(1)} MB`;
  return bytes === 0 ? "0 MB" : "< 0.1 MB";
}
