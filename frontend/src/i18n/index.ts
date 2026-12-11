// Typed dictionary (T-11). Vietnamese is the default; other locales may override any key,
// so the UI is i18n-ready.

import { vi, type Messages } from './vi';

export type MessageKey = keyof Messages;

const dictionaries: Record<string, Partial<Messages>> = { vi };
let locale = 'vi';

export function setLocale(next: string): void {
  if (dictionaries[next]) locale = next;
}

export function hasMessage(key: string): key is MessageKey {
  return key in vi;
}

/** Looks up a message and fills `{name}` placeholders. Falls back to Vietnamese. */
export function t(key: MessageKey, params?: Record<string, string | number>): string {
  const text = dictionaries[locale]?.[key] ?? vi[key];
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (_, name: string) => String(params[name] ?? `{${name}}`));
}
