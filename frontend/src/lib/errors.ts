import { ApiError } from '../api/client';
import { hasMessage, t } from '../i18n';

/** Maps any thrown error to the Vietnamese message for its error code (docs/ux/components.md). */
export function errorMessage(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.code === 'RATE_LIMITED') return t('error.RATE_LIMITED', { n: error.retryAfter ?? 60 });
    const key = `error.${error.code}`;
    return hasMessage(key) ? t(key) : t('error.INTERNAL');
  }
  return t('error.INTERNAL');
}

export function isApiError(error: unknown, code?: string): error is ApiError {
  return error instanceof ApiError && (code === undefined || error.code === code);
}

/** Server-side field validation detail (`{ field, reason }`), if present. */
export function fieldOf(error: unknown): string | null {
  if (error instanceof ApiError && typeof error.details?.field === 'string') return error.details.field;
  return null;
}
