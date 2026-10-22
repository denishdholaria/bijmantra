/**
 * Navigation-provided context for connected workflow deep links.
 *
 * Frozen precedence (connected breeder workflow navigation slice):
 * explicit user input > navigation-provided context > default/empty value.
 *
 * Mechanics that enforce it: callers read params ONCE to seed mount-time
 * state (`useState(() => readNavParam(...))`, `useForm({ defaultValues })`
 * from params) and never sync URL values back into edited state. Clearing or
 * submitting a form never re-reads the URL. Invalid values are NOT sanitized
 * here — they flow into the same field validation + server 422 path as typed
 * input, which stays authoritative.
 */

/** Read one trimmed query value; absent/blank reads as empty string. */
export function readNavParam(searchParams: URLSearchParams, key: string): string {
  return (searchParams.get(key) ?? '').trim();
}

/** True when the params carry any navigation context for the given keys. */
export function hasNavContext(searchParams: URLSearchParams, keys: string[]): boolean {
  return keys.some((key) => readNavParam(searchParams, key).length > 0);
}
