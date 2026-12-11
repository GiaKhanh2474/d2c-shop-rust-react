import { expect, test, type Page } from '@playwright/test';

/** Demo accounts are created by the backend seed (SEED_DEMO_DATA=true) with SEED_DEMO_PASSWORD. */
export const demoPassword = process.env.E2E_DEMO_PASSWORD ?? process.env.SEED_DEMO_PASSWORD ?? '';
export const adminEmail = process.env.E2E_ADMIN_EMAIL ?? process.env.SEED_ADMIN_EMAIL ?? 'admin@example.com';
export const adminPassword = process.env.E2E_ADMIN_PASSWORD ?? process.env.SEED_ADMIN_PASSWORD ?? '';

export function requireDemoPassword() {
  test.skip(!demoPassword, 'Set E2E_DEMO_PASSWORD (the SEED_DEMO_PASSWORD from .env) to run signed-in journeys.');
}

export async function login(page: Page, email: string, password: string) {
  await page.goto('/login');
  const form = page.locator('form').filter({ has: page.getByLabel('Mật khẩu') });
  await form.getByLabel('Email').fill(email);
  await form.getByLabel('Mật khẩu').fill(password);
  await form.getByRole('button', { name: 'Đăng nhập' }).click();
  await expect(page).not.toHaveURL(/\/login/);
}

export function uniqueSuffix(): string {
  return `${Date.now().toString(36)}${Math.floor(Math.random() * 1e4).toString(36)}`;
}
