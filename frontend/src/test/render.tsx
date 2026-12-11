import { render } from '@testing-library/react';
import { createMemoryRouter, RouterProvider } from 'react-router';
import { vi } from 'vitest';

import { setSession } from '../api/client';
import type { AuthResponse, Role } from '../api/types';
import { AppProviders } from '../app/App';
import { createQueryClient } from '../app/queries';
import { routes } from '../app/routes';

export type Handler = (url: URL, init: RequestInit) => { status?: number; body?: unknown; headers?: Record<string, string> } | undefined;

/** Replaces fetch with a router of fake API responses. Unhandled calls return 404 envelopes. */
export function mockApi(handler: Handler) {
  const calls: { url: URL; init: RequestInit }[] = [];
  const spy = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init = {}) => {
    const url = new URL(String(input), 'https://localhost');
    calls.push({ url, init });
    const res = handler(url, init) ?? { status: 404, body: { error: { code: 'NOT_FOUND', message: 'not found', request_id: 'req-test' } } };
    const status = res.status ?? 200;
    return new Response(status === 204 ? null : JSON.stringify(res.body ?? {}), {
      status,
      headers: { 'Content-Type': 'application/json', ...res.headers },
    });
  });
  return { spy, calls };
}

export function session(role: Role, overrides: Partial<AuthResponse['user']> = {}): AuthResponse {
  return {
    access_token: `token-${role}`,
    expires_in: 900,
    user: {
      id: `00000000-0000-4000-8000-00000000000${role === 'BUYER' ? 1 : role === 'SELLER' ? 2 : 3}`,
      email: `${role.toLowerCase()}@example.com`,
      full_name: `Test ${role}`,
      role,
      is_active: true,
      created_at: '2026-01-01T00:00:00Z',
      ...overrides,
    },
  };
}

/** Renders the real route table at `path`, optionally signed in (session restored via refresh). */
export function renderRoute(path: string, opts: { role?: Role } = {}) {
  setSession(null);
  if (opts.role) document.cookie = 'csrf_token=test-csrf; path=/';
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false, staleTime: 0 } });
  const utils = render(
    <AppProviders client={client}>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return { ...utils, router, client };
}

export const page = <T,>(items: T[], total = items.length) => ({ items, page: 1, page_size: 20, total });
