/** "文A", the usual translate sign. */
export function TranslateIcon() {
  return (
    <svg
      aria-hidden
      viewBox="0 0 20 20"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      className="h-3.5 w-3.5"
    >
      <path d="M2 4.5h9M6.5 2.5v2M9 4.5c-.8 3.2-3 6-6.5 7.5M4.2 7.2c1 2 2.6 3.5 4.6 4.5" />
      <path d="m9.5 17.5 4-9 4 9M10.9 14.5h5.2" />
    </svg>
  );
}

/** A speaker, for playing a tutor message again. */
export function ReplayIcon() {
  return (
    <svg aria-hidden viewBox="0 0 20 20" fill="currentColor" className="h-3.5 w-3.5">
      <path d="M10 3.5 5.5 7H3a1 1 0 0 0-1 1v4a1 1 0 0 0 1 1h2.5l4.5 3.5V3.5Z" />
      <path
        d="M13.5 7a4 4 0 0 1 0 6M15.5 5a7 7 0 0 1 0 10"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
      />
    </svg>
  );
}
