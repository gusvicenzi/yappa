// A tiny global toast store (M5.6). Call `toast.error(...)` from anywhere,
// including async handlers; <Toaster /> renders whatever is in the store.

export type ToastKind = "error" | "info";

export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
}

/** How long a toast stays up unless dismissed. Errors linger longer. */
const DURATION_MS: Record<ToastKind, number> = { error: 8000, info: 4000 };

let toasts: Toast[] = [];
let nextId = 1;
const listeners = new Set<() => void>();

function emit() {
  for (const l of listeners) l();
}

function push(kind: ToastKind, message: string) {
  // The same message twice in a row (e.g. a retry that fails the same way)
  // refreshes the existing toast instead of stacking a copy.
  const existing = toasts.find((t) => t.kind === kind && t.message === message);
  if (existing) dismiss(existing.id);
  const id = nextId++;
  toasts = [...toasts, { id, kind, message }].slice(-4);
  emit();
  setTimeout(() => dismiss(id), DURATION_MS[kind]);
}

export function dismiss(id: number) {
  const before = toasts.length;
  toasts = toasts.filter((t) => t.id !== id);
  if (toasts.length !== before) emit();
}

export const toast = {
  error: (message: string) => push("error", message),
  info: (message: string) => push("info", message),
};

/** For `useSyncExternalStore`. */
export function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function getToasts(): Toast[] {
  return toasts;
}
