import { expect, test } from '@playwright/test';

test.describe('storefront (guest)', () => {
  test('HTTP is redirected to HTTPS with HSTS', async ({ request, baseURL }) => {
    const httpUrl = (baseURL ?? 'https://localhost').replace(/^https:/, 'http:');
    const res = await request.get(`${httpUrl}/`, { maxRedirects: 0 });
    expect(res.status()).toBe(301);
    expect(res.headers().location).toMatch(/^https:\/\//);
    const secure = await request.get('/');
    expect(secure.headers()['strict-transport-security']).toContain('max-age=');
  });

  test('home lists products with VND prices @mobile', async ({ page }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'Bán chạy' })).toBeVisible();
    await expect(page.locator('.product-card').first()).toBeVisible();
    await expect(page.locator('.product-card .price').first()).toContainText('₫');
  });

  test('search, sort and open a product', async ({ page }) => {
    await page.goto('/');
    await page.getByRole('searchbox').fill('áo thun');
    await page.getByRole('search').getByRole('button', { name: 'Tìm kiếm' }).click();
    await expect(page).toHaveURL(/\/search\?q=/);
    await expect(page.getByRole('heading', { level: 1 })).toContainText('áo thun');
    await page.getByLabel('Sắp xếp').selectOption('price_asc');
    await expect(page).toHaveURL(/sort=price_asc/);
    await page.locator('.product-card').first().click();
    await expect(page).toHaveURL(/\/p\//);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  });

  test('unknown search shows the empty state', async ({ page }) => {
    await page.goto('/search?q=zzzkhongtontaizzz');
    await expect(page.getByText('Không tìm thấy sản phẩm phù hợp')).toBeVisible();
  });

  test('guests are sent to login from the cart', async ({ page }) => {
    await page.goto('/cart');
    await expect(page).toHaveURL(/\/login\?next=%2Fcart/);
  });

  test('unknown routes render the 404 page', async ({ page }) => {
    await page.goto('/khong-co-trang-nay');
    await expect(page.getByText('Không tìm thấy trang')).toBeVisible();
  });

  test('API errors use the envelope', async ({ request }) => {
    const res = await request.get('/api/v1/orders');
    expect(res.status()).toBe(401);
    const body = await res.json();
    expect(body.error.code).toBe('UNAUTHORIZED');
    expect(body.error.request_id).toBeTruthy();
  });
});
