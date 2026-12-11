import { expect, test } from '@playwright/test';

import { adminEmail, adminPassword, demoPassword, login, requireDemoPassword, uniqueSuffix } from './helpers';

test.describe('buyer journey', () => {
  test.beforeEach(() => requireDemoPassword());

  test('add to cart, checkout with the fake gateway, order becomes PAID', async ({ page }) => {
    await login(page, 'buyer@example.com', demoPassword);
    await page.goto('/search?sort=best_selling');
    await page.locator('.product-card').first().click();

    // Wait for the variant options, then pick the first available option in each group that has
    // no selection yet (clicking a selected chip toggles it off).
    const groups = page.locator('.option-group[role="group"]');
    await expect(groups.first()).toBeVisible();
    for (const group of await groups.all()) {
      if ((await group.locator('button.chip[aria-pressed="true"]').count()) === 0) {
        await group.locator('button.chip:not([disabled])').first().click();
      }
    }
    await page.getByRole('button', { name: 'Thêm vào giỏ' }).first().click();
    await expect(page.getByText('Đã thêm vào giỏ')).toBeVisible();

    await page.goto('/cart');
    await expect(page.locator('.cart-line').first()).toBeVisible();
    await page.getByRole('link', { name: 'Mua hàng' }).click();
    await expect(page).toHaveURL(/\/checkout/);

    if (await page.getByText('Bạn chưa có địa chỉ nhận hàng.').isVisible()) {
      await page.getByLabel('Họ tên người nhận').fill('Nguyễn Văn An');
      await page.getByLabel('Số điện thoại').fill('0912345678');
      await page.getByLabel('Số nhà, tên đường').fill('12 Lê Lợi');
      await page.getByLabel('Phường/Xã').fill('Bến Nghé');
      await page.getByLabel('Quận/Huyện').fill('Quận 1');
      await page.getByLabel('Tỉnh/Thành phố').fill('TP. Hồ Chí Minh');
      await page.getByRole('button', { name: 'Lưu' }).click();
    }
    await expect(page.getByText('Tổng thanh toán')).toBeVisible();
    await page.getByRole('button', { name: 'Đặt hàng' }).click();

    await expect(page).toHaveURL(/\/fake-pay\//);
    await page.getByRole('link', { name: 'Thanh toán thành công' }).click();
    await expect(page).toHaveURL(/\/account\/orders\/.+payment=success/);
    await expect(page.getByText('Đã thanh toán').first()).toBeVisible({ timeout: 20_000 });
  });

  test('a buyer cannot open another role area', async ({ page }) => {
    await login(page, 'buyer@example.com', demoPassword);
    await page.goto('/admin');
    await expect(page.getByText('Bạn không có quyền truy cập')).toBeVisible();
  });
});

test.describe('seller journey', () => {
  test.beforeEach(() => requireDemoPassword());

  test('create a product and find it in the list', async ({ page }) => {
    const name = `Áo thử nghiệm E2E ${uniqueSuffix()}`;
    await login(page, 'seller@example.com', demoPassword);
    await expect(page).toHaveURL(/\/seller/);
    await page.goto('/seller/products/new');
    await page.getByLabel('Tên sản phẩm').fill(name);
    await page.getByLabel('Mô tả', { exact: true }).fill('Sản phẩm tạo bởi kiểm thử tự động.');
    await page.getByRole('combobox', { name: 'Danh mục' }).selectOption({ index: 1 });
    await page.getByLabel('Trạng thái').selectOption('ACTIVE');
    await page.getByLabel('SKU').fill(`E2E-${uniqueSuffix()}`);
    await page.getByLabel('Kích cỡ').fill('M');
    await page.getByLabel('Màu', { exact: true }).fill('Trắng');
    await page.getByLabel('Giá (₫)').fill('199000');
    await page.getByLabel('Tồn kho').fill('10');
    await page.getByRole('button', { name: 'Lưu' }).click();
    await expect(page.getByText('Đã lưu sản phẩm.')).toBeVisible();
    await expect(page.getByRole('cell', { name })).toBeVisible();
  });

  test('client validation blocks an invalid price', async ({ page }) => {
    await login(page, 'seller@example.com', demoPassword);
    await page.goto('/seller/products/new');
    await page.getByLabel('Tên sản phẩm').fill('Áo');
    await page.getByLabel('Giá (₫)').fill('');
    await page.getByRole('button', { name: 'Lưu' }).click();
    await expect(page.getByText(/Nhập số nguyên từ 0 đến/).first()).toBeVisible();
    await expect(page).toHaveURL(/\/seller\/products\/new/);
  });
});

test.describe('admin journey', () => {
  test.beforeEach(() => test.skip(!adminPassword, 'Set E2E_ADMIN_PASSWORD (SEED_ADMIN_PASSWORD) to run admin journeys.'));

  test('dashboard, users and audit log', async ({ page }) => {
    await login(page, adminEmail, adminPassword);
    await expect(page).toHaveURL(/\/admin/);
    await expect(page.getByText('Doanh thu hôm nay')).toBeVisible();
    await page.getByRole('link', { name: 'Người dùng' }).click();
    await expect(page.getByRole('cell', { name: 'buyer@example.com' })).toBeVisible();
    await page.getByRole('link', { name: 'Nhật ký quản trị' }).click();
    await expect(page.getByRole('heading', { name: 'Nhật ký quản trị' })).toBeVisible();
  });

  test('admin adds a product from the UI and it appears in the store', async ({ page }) => {
    const name = `Sản phẩm admin E2E ${uniqueSuffix()}`;
    await login(page, adminEmail, adminPassword);
    await page.goto('/admin/products');
    await page.getByRole('link', { name: 'Thêm sản phẩm' }).first().click();
    await expect(page).toHaveURL(/\/admin\/products\/new/);
    await page.getByLabel('Tên sản phẩm').fill(name);
    await page.getByLabel('Mô tả', { exact: true }).fill('Sản phẩm do quản trị viên thêm qua giao diện.');
    await page.getByRole('combobox', { name: 'Danh mục' }).selectOption({ index: 1 });
    await page.getByLabel('Trạng thái').selectOption('ACTIVE');
    await page.getByLabel('SKU').fill(`ADM-${uniqueSuffix()}`);
    await page.getByLabel('Kích cỡ').fill('L');
    await page.getByLabel('Màu', { exact: true }).fill('Đen');
    await page.getByLabel('Giá (₫)').fill('259000');
    await page.getByLabel('Tồn kho').fill('5');
    await page.getByRole('button', { name: 'Lưu' }).click();
    await expect(page.getByText('Đã lưu sản phẩm.')).toBeVisible();
    await expect(page.getByRole('cell', { name })).toBeVisible();

    // The catalog cache is invalidated on write, so the storefront search finds it at once.
    await page.goto(`/search?q=${encodeURIComponent(name)}`);
    await expect(page.locator('.product-card', { hasText: name })).toBeVisible();
  });
});
