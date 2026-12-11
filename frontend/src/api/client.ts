// Fetch wrapper: same-origin HTTPS only, access token kept in memory (never in storage),
// one transparent refresh on 401, CSRF double-submit header for cookie-based auth calls.

import type { ApiErrorBody, AuthResponse } from './types';

export const API_BASE = '/api/v1';

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly details: Record<string, unknown> | null;
  readonly requestId: string;
  readonly retryAfter: number | null;

  constructor(status: number, code: string, message: string, details: Record<string, unknown> | null, requestId: string, retryAfter: number | null) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.details = details;
    this.requestId = requestId;
    this.retryAfter = retryAfter;
  }
}

type SessionListener = (session: AuthResponse | null) => void;

let accessToken: string | null = null;
let refreshInFlight: Promise<AuthResponse | null> | null = null;
const listeners = new Set<SessionListener>();

export function setSession(session: AuthResponse | null): void {
  accessToken = session?.access_token ?? null;
  listeners.forEach((l) => l(session));
}

export function onSessionChange(listener: SessionListener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function hasAccessToken(): boolean {
  return accessToken !== null;
}

export function readCookie(name: string): string | null {
  const match = document.cookie.split('; ').find((part) => part.startsWith(`${name}=`));
  return match ? decodeURIComponent(match.slice(name.length + 1)) : null;
}

async function toApiError(response: Response): Promise<ApiError> {
  const retryHeader = response.headers.get('Retry-After');
  const retryAfter = retryHeader ? Number.parseInt(retryHeader, 10) : null;
  try {
    const body = (await response.json()) as ApiErrorBody;
    const e = body.error;
    return new ApiError(response.status, e.code, e.message, e.details ?? null, e.request_id, Number.isFinite(retryAfter) ? retryAfter : null);
  } catch {
    return new ApiError(response.status, response.status >= 500 ? 'INTERNAL' : 'UNKNOWN', response.statusText, null, '', retryAfter);
  }
}

/** Rotates the refresh cookie. Returns null when there is no valid session. */
export function refreshSession(): Promise<AuthResponse | null> {
  if (refreshInFlight) return refreshInFlight;
  const run = (async (): Promise<AuthResponse | null> => {
    const csrf = readCookie('csrf_token');
    if (!csrf) {
      setSession(null);
      return null;
    }
    try {
      const response = await fetch(`${API_BASE}/auth/refresh`, {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'X-CSRF-Token': csrf },
      });
      if (!response.ok) {
        setSession(null);
        return null;
      }
      const session = (await response.json()) as AuthResponse;
      setSession(session);
      return session;
    } catch {
      return null;
    }
  })();
  // Clear the shared promise only after it is stored: the body can finish synchronously
  // (no cookie), and an inner `finally` would then run before the assignment.
  refreshInFlight = run;
  void run.finally(() => {
    if (refreshInFlight === run) refreshInFlight = null;
  });
  return run;
}

export interface RequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  body?: unknown;
  query?: object;
  headers?: Record<string, string>;
  csrf?: boolean;
  signal?: AbortSignal;
}

export function buildQuery(query?: object): string {
  if (!query) return '';
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value === undefined || value === null || value === '') continue;
    params.set(key, String(value));
  }
  const text = params.toString();
  return text ? `?${text}` : '';
}

async function send(path: string, options: RequestOptions): Promise<Response> {
  const headers: Record<string, string> = { Accept: 'application/json', ...options.headers };
  if (options.body !== undefined) headers['Content-Type'] = 'application/json';
  if (accessToken) headers.Authorization = `Bearer ${accessToken}`;
  if (options.csrf) {
    const csrf = readCookie('csrf_token');
    if (csrf) headers['X-CSRF-Token'] = csrf;
  }
  return fetch(`${API_BASE}${path}${buildQuery(options.query)}`, {
    method: options.method ?? 'GET',
    headers,
    body: options.body === undefined ? undefined : JSON.stringify(options.body),
    credentials: 'same-origin',
    signal: options.signal,
  });
}

export async function api<T>(path: string, options: RequestOptions = {}): Promise<T> {
  let response: Response;
  try {
    response = await send(path, options);
    if (response.status === 401 && accessToken && !path.startsWith('/auth/')) {
      const session = await refreshSession();
      if (session) response = await send(path, options);
    }
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === 'AbortError') throw cause;
    throw new ApiError(0, 'NETWORK', 'Network error', null, '', null);
  }
  if (!response.ok) throw await toApiError(response);
  if (response.status === 204) return undefined as T;
  return (await response.json()) as T;
}
