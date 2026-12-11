// Client-side validation mirroring the server rules (docs/ux/components.md, openapi.yaml).
// Every function returns an error message, or null when the value is valid.

import { t } from '../i18n';

const charLen = (value: string) => [...value].length;

export function validateEmail(value: string): string | null {
  const email = value.trim();
  const ok = email.length > 0 && email.length <= 254 && /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email);
  return ok ? null : t('validation.email');
}

export function validatePassword(value: string): string | null {
  const n = charLen(value);
  return n >= 8 && n <= 128 ? null : t('validation.password');
}

export function validateLength(value: string, min: number, max: number): string | null {
  const n = charLen(value.trim());
  if (n < min || n > max) return min > 0 ? t('validation.length', { min, max }) : t('validation.maxLength', { max });
  return null;
}

export function validatePhone(value: string): string | null {
  const phone = value.trim().replace(/[ .]/g, '');
  return /^(\+84|0)[0-9]{9,10}$/.test(phone) ? null : t('validation.phone');
}

export function validateIntRange(value: string | number, min: number, max: number): string | null {
  const text = String(value).trim();
  if (!/^-?\d+$/.test(text)) return t('validation.integerRange', { min, max });
  const n = Number(text);
  return n >= min && n <= max ? null : t('validation.integerRange', { min, max });
}

export function normalizeCoupon(value: string): string {
  return value.trim().toUpperCase();
}

export function validateCoupon(value: string): string | null {
  const code = normalizeCoupon(value);
  if (code === '') return null;
  return /^[A-Z0-9_-]{3,40}$/.test(code) ? null : t('validation.coupon');
}

/** Mirrors is_allowed_image_url in backend/src/domain/catalog.rs. */
export function validateImageUrl(value: string): string | null {
  const url = value.trim();
  const prefixOk = url.startsWith('https://') || (url.startsWith('/') && !url.startsWith('//'));
  const charsOk = !/[\s"<>\u0000-\u001f\u007f]/.test(url);
  return prefixOk && charsOk && url.length <= 500 ? null : t('validation.imageUrl');
}

export const LIMITS = {
  maxPriceVnd: 1_000_000_000,
  maxStock: 1_000_000,
  maxQuantity: 999,
  maxVariants: 100,
  maxImages: 10,
} as const;

export type FieldErrors<K extends string> = Partial<Record<K, string>>;

/** Returns only the fields that have an error. */
export function collectErrors<K extends string>(checks: Record<K, string | null>): FieldErrors<K> {
  const out: FieldErrors<K> = {};
  for (const key of Object.keys(checks) as K[]) {
    const message = checks[key];
    if (message) out[key] = message;
  }
  return out;
}
