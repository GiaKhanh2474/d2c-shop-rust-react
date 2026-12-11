import { afterEach, describe, expect, it } from 'vitest';

import { ApiError, api, buildQuery, hasAccessToken, refreshSession, setSession } from './client';
import { orderApi } from './endpoints';
import { mockApi, session } from '../test/render';

afterEach(() => setSession(null));

describe('api client', () => {
  it('builds query strings without empty values', () => {
    expect(buildQuery({ q: 'áo thun', page: 2, size: undefined, color: '' })).toBe('?q=%C3%A1o+thun&page=2');
    expect(buildQuery({})).toBe('');
  });

  it('parses the error envelope', async () => {
    mockApi(() => ({
      status: 409,
      body: { error: { code: 'OUT_OF_STOCK', message: 'Out of stock', details: { variant_ids: ['v1'] }, request_id: 'req-1' } },
    }));
    const error = await api('/orders', { method: 'POST', body: {} }).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 409, code: 'OUT_OF_STOCK', requestId: 'req-1', details: { variant_ids: ['v1'] } });
  });

  it('reports Retry-After on rate limiting', async () => {
    mockApi(() => ({ status: 429, headers: { 'Retry-After': '42' }, body: { error: { code: 'RATE_LIMITED', message: 'slow', request_id: 'r' } } }));
    const error = (await api('/auth/login', { method: 'POST', body: {} }).catch((e: unknown) => e)) as ApiError;
    expect(error.retryAfter).toBe(42);
  });

  it('maps network failures to a NETWORK error', async () => {
    const { spy } = mockApi(() => undefined);
    spy.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    const error = (await api('/products').catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('NETWORK');
  });

  it('sends the bearer token and same-origin credentials', async () => {
    setSession(session('BUYER'));
    const { calls } = mockApi(() => ({ body: { items: [], subtotal_vnd: 0 } }));
    await api('/cart');
    const headers = calls[0]?.init.headers as Record<string, string>;
    expect(headers.Authorization).toBe('Bearer token-BUYER');
    expect(calls[0]?.init.credentials).toBe('same-origin');
  });

  it('sends the Idempotency-Key header when placing an order', async () => {
    setSession(session('BUYER'));
    const { calls } = mockApi(() => ({ status: 201, body: { id: 'o1' } }));
    await orderApi.place('addr-1', 'WELCOME10', 'key-123');
    const headers = calls[0]?.init.headers as Record<string, string>;
    expect(headers['Idempotency-Key']).toBe('key-123');
    expect(JSON.parse(String(calls[0]?.init.body))).toEqual({ address_id: 'addr-1', coupon_code: 'WELCOME10' });
  });

  it('refreshes once on 401 and retries with the new token', async () => {
    setSession(session('BUYER'));
    document.cookie = 'csrf_token=csrf-abc; path=/';
    let cartCalls = 0;
    const { calls } = mockApi((url) => {
      if (url.pathname === '/api/v1/auth/refresh') return { body: { ...session('BUYER'), access_token: 'fresh' } };
      if (url.pathname === '/api/v1/cart') {
        cartCalls += 1;
        return cartCalls === 1 ? { status: 401, body: { error: { code: 'UNAUTHORIZED', message: 'expired', request_id: 'r' } } } : { body: { items: [], subtotal_vnd: 0 } };
      }
      return undefined;
    });
    await expect(api('/cart')).resolves.toEqual({ items: [], subtotal_vnd: 0 });
    const refresh = calls.find((c) => c.url.pathname === '/api/v1/auth/refresh');
    expect((refresh?.init.headers as Record<string, string>)['X-CSRF-Token']).toBe('csrf-abc');
    const retried = calls.filter((c) => c.url.pathname === '/api/v1/cart')[1];
    expect((retried?.init.headers as Record<string, string>).Authorization).toBe('Bearer fresh');
  });

  it('can refresh after an earlier attempt without a cookie (regression)', async () => {
    mockApi((url) => (url.pathname === '/api/v1/auth/refresh' ? { body: session('SELLER') } : undefined));
    await expect(refreshSession()).resolves.toBeNull();
    document.cookie = 'csrf_token=later; path=/';
    await expect(refreshSession()).resolves.toMatchObject({ user: { role: 'SELLER' } });
  });

  it('does not call refresh without a CSRF cookie', async () => {
    const { calls } = mockApi(() => undefined);
    await expect(refreshSession()).resolves.toBeNull();
    expect(calls).toHaveLength(0);
    expect(hasAccessToken()).toBe(false);
  });
});
