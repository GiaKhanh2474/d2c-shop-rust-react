// One function per OpenAPI operation.

import { api } from './client';
import type {
  Address,
  AddressInput,
  AuditLog,
  AuthResponse,
  Cart,
  Category,
  Coupon,
  CouponInput,
  Dashboard,
  Order,
  OrderStatus,
  Page,
  ProductDetail,
  ProductInput,
  ProductQuery,
  ProductStatus,
  ProductSummary,
  Quote,
  Review,
  Role,
  StartedPayment,
  User,
  Uuid,
} from './types';

export const authApi = {
  register: (body: { email: string; password: string; full_name: string }) =>
    api<AuthResponse>('/auth/register', { method: 'POST', body }),
  login: (body: { email: string; password: string }) => api<AuthResponse>('/auth/login', { method: 'POST', body }),
  logout: () => api<void>('/auth/logout', { method: 'POST', csrf: true }),
  me: () => api<User>('/auth/me'),
};

export const catalogApi = {
  categories: () => api<Category[]>('/categories'),
  products: (query: ProductQuery) => api<Page<ProductSummary>>('/products', { query }),
  product: (slug: string) => api<ProductDetail>(`/products/${encodeURIComponent(slug)}`),
  reviews: (productId: Uuid, page = 1) => api<Page<Review>>(`/products/${productId}/reviews`, { query: { page, page_size: 10 } }),
  createReview: (productId: Uuid, body: { rating: number; content?: string }) =>
    api<Review>(`/products/${productId}/reviews`, { method: 'POST', body }),
};

export const cartApi = {
  get: () => api<Cart>('/cart'),
  add: (variant_id: Uuid, quantity: number) => api<Cart>('/cart/items', { method: 'POST', body: { variant_id, quantity } }),
  setQuantity: (id: Uuid, quantity: number) => api<Cart>(`/cart/items/${id}`, { method: 'PATCH', body: { quantity } }),
  remove: (id: Uuid) => api<Cart>(`/cart/items/${id}`, { method: 'DELETE' }),
};

export const addressApi = {
  list: () => api<Address[]>('/addresses'),
  create: (body: AddressInput) => api<Address>('/addresses', { method: 'POST', body }),
  update: (id: Uuid, body: AddressInput) => api<Address>(`/addresses/${id}`, { method: 'PUT', body }),
  remove: (id: Uuid) => api<void>(`/addresses/${id}`, { method: 'DELETE' }),
};

export const orderApi = {
  quote: (address_id: Uuid, coupon_code?: string) =>
    api<Quote>('/checkout/quote', { method: 'POST', body: { address_id, coupon_code: coupon_code || undefined } }),
  place: (address_id: Uuid, coupon_code: string | undefined, idempotencyKey: string) =>
    api<Order>('/orders', {
      method: 'POST',
      body: { address_id, coupon_code: coupon_code || undefined },
      headers: { 'Idempotency-Key': idempotencyKey },
    }),
  list: (query: { status?: OrderStatus; page?: number; page_size?: number }) => api<Page<Order>>('/orders', { query }),
  get: (id: Uuid) => api<Order>(`/orders/${id}`),
  cancel: (id: Uuid, idempotencyKey: string, reason?: string) =>
    api<Order>(`/orders/${id}/cancel`, { method: 'POST', body: { reason }, headers: { 'Idempotency-Key': idempotencyKey } }),
  advance: (id: Uuid, status: 'SHIPPED' | 'DELIVERED', idempotencyKey: string) =>
    api<Order>(`/orders/${id}/status`, { method: 'POST', body: { status }, headers: { 'Idempotency-Key': idempotencyKey } }),
  pay: (id: Uuid, idempotencyKey: string) =>
    api<StartedPayment>(`/orders/${id}/payments`, { method: 'POST', headers: { 'Idempotency-Key': idempotencyKey } }),
};

export const sellerApi = {
  products: (query: { q?: string; status?: ProductStatus; page?: number }) =>
    api<Page<ProductDetail>>('/seller/products', { query: { ...query, page_size: 20 } }),
  product: (id: Uuid) => api<ProductDetail>(`/seller/products/${id}`),
  create: (body: ProductInput) => api<ProductDetail>('/seller/products', { method: 'POST', body }),
  update: (id: Uuid, body: ProductInput) => api<ProductDetail>(`/seller/products/${id}`, { method: 'PUT', body }),
};

export const adminApi = {
  dashboard: () => api<Dashboard>('/admin/dashboard'),
  users: (query: { q?: string; role?: Role; page?: number }) => api<Page<User>>('/admin/users', { query: { ...query, page_size: 20 } }),
  createUser: (body: { email: string; password: string; full_name: string; role: Role }) =>
    api<User>('/admin/users', { method: 'POST', body }),
  setStatus: (id: Uuid, is_active: boolean) => api<User>(`/admin/users/${id}/status`, { method: 'POST', body: { is_active } }),
  setRole: (id: Uuid, role: Role) => api<User>(`/admin/users/${id}/role`, { method: 'POST', body: { role } }),
  auditLogs: (query: { action?: string; from?: string; to?: string; page?: number }) =>
    api<Page<AuditLog>>('/admin/audit-logs', { query: { ...query, page_size: 20 } }),
  createCategory: (body: { name: string; parent_id?: Uuid | null }) => api<Category>('/admin/categories', { method: 'POST', body }),
  coupons: () => api<Coupon[]>('/admin/coupons'),
  createCoupon: (body: CouponInput) => api<Coupon>('/admin/coupons', { method: 'POST', body }),
};
