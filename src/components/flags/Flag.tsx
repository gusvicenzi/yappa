// Flags vendored from flag-icons (MIT, see LICENSE-flag-icons), 4:3 variants.
// To add one: copy flags/4x3/<code>.svg from github.com/lipis/flag-icons
// here and import it below. Emoji flags aren't used because Windows renders
// them as letters.
import br from "./br.svg";
import de from "./de.svg";
import es from "./es.svg";
import gb from "./gb.svg";
import it from "./it.svg";

const FLAGS: Record<string, string> = { br, de, es, gb, it };

/**
 * A small flag for a pack's `flag` key (an ISO 3166 country code). Unknown
 * keys fall back to a badge with the language code ("ES"). Always show the
 * language name next to it: a flag stands for a country, not a language.
 */
export function Flag({
  flag,
  code,
  className = "h-3.5",
}: {
  flag: string;
  /** Language code for the fallback badge. */
  code: string;
  className?: string;
}) {
  const src = FLAGS[flag];
  if (!src) {
    return (
      <span
        aria-hidden
        className={`inline-flex aspect-[4/3] items-center justify-center rounded-sm bg-slate-200 text-[9px] leading-none font-semibold text-slate-700 ${className}`}
      >
        {code.slice(0, 2).toUpperCase()}
      </span>
    );
  }
  return (
    <img
      src={src}
      alt=""
      aria-hidden
      className={`inline-block aspect-[4/3] rounded-sm object-cover shadow-[0_0_0_1px_rgba(0,0,0,0.08)] ${className}`}
    />
  );
}
