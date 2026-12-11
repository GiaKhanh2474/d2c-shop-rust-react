import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import type { Cart, ProductDetail, ProductSummary } from '../api/types';
import { mockApi, page, renderRoute, session } from '../test/render';

const summary = (over: Partial<ProductSummary> = {}): ProductSummary => ({
  id: 'p1',
  slug: 'ao-thun-basic',
  name: 'Áo thun cotton cổ tròn',
  thumbnail_url: '/img/placeholder/ao-thun-nam.svg',
  min_price_vnd: 159000,
  max_price_vnd: 159000,
  rating_avg: 4.5,
  rating_count: 12,
  sold_count: 1200,
  in_stock: true,
  ...over,
});

const detail: ProductDetail = {
  ...summary(),
  description: 'Áo thun 100% cotton.',
  status: 'ACTIVE',
  category: { id: 'c1', parent_id: 'c0', name: 'Áo thun nam', slug: 'ao-thun-nam' },
  seller_id: 's1',
  variants: [
    { id: 'v1', sku: 'TS-W-M', size: 'M', color: 'Trắng', price_vnd: 159000, stock: 3 },
    { id: 'v2', sku: 'TS-B-L', size: 'L', color: 'Đen', price_vnd: 169000, stock: 0 },
  ],
  images: [],
};

const cart: Cart = {
  items: [
    {
      id: 'ci1',
      variant_id: 'v1',
      product_id: 'p1',
      product_name: 'Áo thun cotton cổ tròn',
      product_slug: 'ao-thun-basic',
      thumbnail_url: null,
      size: 'M',
      color: 'Trắng',
      quantity: 2,
      unit_price_vnd: 159000,
      line_total_vnd: 318000,
      available_stock: 3,
    },
  ],
  subtotal_vnd: 318000,
};

const json = (body: unknown, status = 200) => ({ status, body });

describe('home and catalog', () => {
  it('renders products with VND prices', async () => {
    mockApi((url) => {
      if (url.pathname === '/api/v1/categories') return json([]);
      if (url.pathname === '/api/v1/products') return json(page([summary()]));
      return undefined;
    });
    renderRoute('/');
    expect((await screen.findAllByText('Áo thun cotton cổ tròn')).length).toBeGreaterThan(0);
    expect(screen.getAllByText('159.000 ₫').length).toBeGreaterThan(0);
  });

  it('shows the empty state when search finds nothing', async () => {
    mockApi((url) => {
      if (url.pathname === '/api/v1/categories') return json([]);
      if (url.pathname === '/api/v1/products') return json(page([]));
      return undefined;
    });
    renderRoute('/search?q=khongco');
    expect(await screen.findByText('Không tìm thấy sản phẩm phù hợp')).toBeInTheDocument();
  });

  it('shows the error state with a retry button and request id', async () => {
    mockApi((url) => {
      if (url.pathname === '/api/v1/categories') return json([]);
      if (url.pathname === '/api/v1/products') return json({ error: { code: 'SERVICE_UNAVAILABLE', message: 'down', request_id: 'req-42' } }, 503);
      return undefined;
    });
    renderRoute('/search');
    expect(await screen.findByText('Hệ thống đang bận, vui lòng thử lại sau ít phút.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Thử lại' })).toBeInTheDocument();
    expect(screen.getByText('Mã yêu cầu: req-42')).toBeInTheDocument();
  });

  it('passes filters to the API from the URL', async () => {
    const { calls } = mockApi((url) => {
      if (url.pathname === '/api/v1/categories') return json([]);
      if (url.pathname === '/api/v1/products') return json(page([summary()]));
      return undefined;
    });
    renderRoute('/search?q=ao&min_price=100000&sort=price_asc&size=M');
    await screen.findAllByText('Áo thun cotton cổ tròn');
    const req = calls.find((c) => c.url.pathname === '/api/v1/products');
    expect(Object.fromEntries(req?.url.searchParams ?? [])).toMatchObject({ q: 'ao', min_price: '100000', sort: 'price_asc', size: 'M', page: '1' });
  });
});

describe('product page', () => {
  it('renders review content as text (XSS-safe)', async () => {
    mockApi((url) => {
      if (url.pathname === '/api/v1/categories') return json([]);
      if (url.pathname === '/api/v1/products/ao-thun-basic') return json(detail);
      if (url.pathname === '/api/v1/products/p1/reviews')
        return json(page([{ id: 'r1', product_id: 'p1', user_id: 'u1', user_name: 'An', rating: 5, content: '<img src=x onerror=alert(1)>', created_at: '2026-01-01T00:00:00Z' }]));
      return undefined;
    });
    const { container } = renderRoute('/p/ao-thun-basic');
    expect(await screen.findByText('<img src=x onerror=alert(1)>')).toBeInTheDocument();
    expect(container.querySelector('img[src="x"]')).toBeNull();
  });

  it('disables unavailable variants and asks guests to log in', async () => {
    mockApi((url) => {
      if (url.pathname === '/api/v1/categories') return json([]);
      if (url.pathname === '/api/v1/products/ao-thun-basic') return json(detail);
      if (url.pathname === '/api/v1/products/p1/reviews') return json(page([]));
      return undefined;
    });
    renderRoute('/p/ao-thun-basic');
    const size = await screen.findByRole('button', { name: 'L' });
    expect(size).toBeDisabled();
    expect(screen.getAllByRole('button', { name: 'Đăng nhập để mua hàng' }).length).toBeGreaterThan(0);
  });

  it('shows 404 for an unknown product', async () => {
    mockApi((url) => (url.pathname === '/api/v1/categories' ? json([]) : undefined));
    renderRoute('/p/khong-ton-tai');
    expect(await screen.findByText('Không tìm thấy trang')).toBeInTheDocument();
  });
});

describe('auth', () => {
  it('validates the login form on the client before calling the API', async () => {
    const { calls } = mockApi((url) => (url.pathname === '/api/v1/categories' ? json([]) : undefined));
    renderRoute('/login');
    const form = (await screen.findByRole('heading', { name: 'Đăng nhập' })).parentElement as HTMLElement;
    await userEvent.type(within(form).getByLabelText('Email'), 'not-an-email');
    await userEvent.click(within(form).getByRole('button', { name: 'Đăng nhập' }));
    expect(await screen.findByText('Email không hợp lệ.')).toBeInTheDocument();
    expect(calls.some((c) => c.url.pathname === '/api/v1/auth/login')).toBe(false);
  });

  it('shows a generic message on wrong credentials', async () => {
    mockApi((url) => {
      if (url.pathname === '/api/v1/categories') return json([]);
      if (url.pathname === '/api/v1/auth/login') return json({ error: { code: 'UNAUTHORIZED', message: 'bad', request_id: 'r' } }, 401);
      return undefined;
    });
    renderRoute('/login');
    const form = (await screen.findByRole('heading', { name: 'Đăng nhập' })).parentElement as HTMLElement;
    await userEvent.type(within(form).getByLabelText('Email'), 'buyer@example.com');
    await userEvent.type(within(form).getByLabelText('Mật khẩu'), 'wrong-password');
    await userEvent.click(within(form).getByRole('button', { name: 'Đăng nhập' }));
    expect(await screen.findByText('Email hoặc mật khẩu không đúng.')).toBeInTheDocument();
  });

  it('redirects guests from protected pages to login', async () => {
    mockApi((url) => (url.pathname === '/api/v1/categories' ? json([]) : undefined));
    const { router } = renderRoute('/cart');
    await waitFor(() => expect(router.state.location.pathname).toBe('/login'));
    expect(router.state.location.search).toBe('?next=%2Fcart');
  });

  it('shows 403 when a buyer opens the admin area', async () => {
    mockApi((url) => {
      if (url.pathname === '/api/v1/auth/refresh') return json(session('BUYER'));
      if (url.pathname === '/api/v1/categories') return json([]);
      if (url.pathname === '/api/v1/cart') return json(cart);
      return undefined;
    });
    renderRoute('/admin', { role: 'BUYER' });
    expect(await screen.findByText('Bạn không có quyền truy cập')).toBeInTheDocument();
  });
});

describe('cart and checkout', () => {
  const buyerApi = (extra: (url: URL, init: RequestInit) => ReturnType<typeof json> | undefined = () => undefined) =>
    mockApi((url, init) => {
      if (url.pathname === '/api/v1/auth/refresh') return json(session('BUYER'));
      if (url.pathname === '/api/v1/categories') return json([]);
      return extra(url, init);
    });

  it('shows the empty cart state', async () => {
    buyerApi((url) => (url.pathname === '/api/v1/cart' ? json({ items: [], subtotal_vnd: 0 }) : undefined));
    renderRoute('/cart', { role: 'BUYER' });
    expect(await screen.findByText('Giỏ hàng của bạn đang trống')).toBeInTheDocument();
  });

  it('lists cart lines with the server-computed subtotal', async () => {
    buyerApi((url) => (url.pathname === '/api/v1/cart' ? json(cart) : undefined));
    renderRoute('/cart', { role: 'BUYER' });
    expect(await screen.findByRole('link', { name: 'Áo thun cotton cổ tròn' })).toBeInTheDocument();
    expect(screen.getAllByText('318.000 ₫').length).toBeGreaterThanOrEqual(2);
  });

  it('places an order once with an Idempotency-Key and goes to payment', async () => {
    const assign = vi.fn();
    const original = window.location;
    Object.defineProperty(window, 'location', { configurable: true, value: { ...original, assign, origin: 'https://localhost' } });
    try {
      const { calls } = buyerApi((url, init) => {
        if (url.pathname === '/api/v1/cart') return json(cart);
        if (url.pathname === '/api/v1/addresses')
          return json([{ id: 'a1', recipient_name: 'An', phone: '0912345678', line1: '1 Lê Lợi', ward: 'Bến Nghé', district: 'Quận 1', province: 'TP. Hồ Chí Minh', is_default: true }]);
        if (url.pathname === '/api/v1/checkout/quote') return json({ subtotal_vnd: 318000, discount_vnd: 0, shipping_fee_vnd: 30000, total_vnd: 348000, coupon_code: null });
        if (url.pathname === '/api/v1/orders' && init.method === 'POST') return json({ id: 'o1', code: 'MAM-1', status: 'PENDING' }, 201);
        if (url.pathname === '/api/v1/orders/o1/payments') return json({ payment_id: 'pay1', provider: 'fake', redirect_url: 'https://localhost/fake-pay/pay1?amount=348000&order=MAM-1' }, 201);
        return undefined;
      });
      renderRoute('/checkout', { role: 'BUYER' });
      expect(await screen.findByText('348.000 ₫')).toBeInTheDocument();
      await userEvent.click(screen.getByRole('button', { name: 'Đặt hàng' }));
      await waitFor(() => expect(assign).toHaveBeenCalledWith('https://localhost/fake-pay/pay1?amount=348000&order=MAM-1'));
      const orderCalls = calls.filter((c) => c.url.pathname === '/api/v1/orders' && c.init.method === 'POST');
      expect(orderCalls).toHaveLength(1);
      expect((orderCalls[0]?.init.headers as Record<string, string>)['Idempotency-Key']).toMatch(/.{8,}/);
    } finally {
      Object.defineProperty(window, 'location', { configurable: true, value: original });
    }
  });

  it('rejects a malformed coupon on the client', async () => {
    const { calls } = buyerApi((url) => {
      if (url.pathname === '/api/v1/cart') return json(cart);
      if (url.pathname === '/api/v1/addresses') return json([]);
      return undefined;
    });
    renderRoute('/checkout', { role: 'BUYER' });
    const input = await screen.findByLabelText('Mã giảm giá');
    await userEvent.type(input, 'x!');
    await userEvent.click(screen.getByRole('button', { name: 'Áp dụng' }));
    expect(await screen.findByText(/Mã chỉ gồm chữ in hoa/)).toBeInTheDocument();
    expect(calls.some((c) => c.url.pathname === '/api/v1/checkout/quote')).toBe(false);
  });
});
