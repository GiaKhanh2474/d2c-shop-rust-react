// Route table from docs/ux/sitemap-and-flows.md.

import type { RouteObject } from 'react-router';

import { t } from '../i18n';
import { AccountPage, AddressesPage } from '../pages/AccountPages';
import { AdminAuditPage, AdminCategoriesPage, AdminCouponsPage, AdminDashboardPage, AdminUsersPage } from '../pages/AdminPages';
import { LoginPage, RegisterPage } from '../pages/AuthPages';
import { CartPage } from '../pages/CartPage';
import { CatalogPage, HomePage } from '../pages/CatalogPages';
import { CheckoutPage } from '../pages/CheckoutPage';
import { FakePayPage } from '../pages/FakePayPage';
import { OrderDetailPage, OrderListPage } from '../pages/OrderPages';
import { ProductPage } from '../pages/ProductPage';
import { ProductEditorPage, SellerProductsPage } from '../pages/SellerPages';
import { ForbiddenPage, NotFoundPage } from '../pages/StatusPages';
import { RequireAuth } from './guards';
import { Layout, SideLayout } from './Layout';

const sellerLinks = () => [
  { to: '/seller', label: t('seller.products'), end: true },
  { to: '/seller/products/new', label: t('seller.newProduct') },
  { to: '/seller/orders', label: t('seller.orders') },
];

const adminLinks = () => [
  { to: '/admin', label: t('admin.dashboard'), end: true },
  { to: '/admin/orders', label: t('admin.orders') },
  { to: '/admin/products', label: t('admin.products') },
  { to: '/admin/users', label: t('admin.users') },
  { to: '/admin/coupons', label: t('admin.coupons') },
  { to: '/admin/categories', label: t('admin.categories') },
  { to: '/admin/audit-logs', label: t('admin.audit') },
];

export const routes: RouteObject[] = [
  {
    element: <Layout />,
    children: [
      { index: true, element: <HomePage /> },
      { path: 'search', element: <CatalogPage /> },
      { path: 'c/:slug', element: <CatalogPage /> },
      { path: 'p/:slug', element: <ProductPage /> },
      { path: 'login', element: <LoginPage /> },
      { path: 'register', element: <RegisterPage /> },
      { path: 'fake-pay/:paymentId', element: <FakePayPage /> },
      {
        path: 'cart',
        element: (
          <RequireAuth roles={['BUYER']}>
            <CartPage />
          </RequireAuth>
        ),
      },
      {
        path: 'checkout',
        element: (
          <RequireAuth roles={['BUYER']}>
            <CheckoutPage />
          </RequireAuth>
        ),
      },
      {
        path: 'account',
        children: [
          {
            index: true,
            element: (
              <RequireAuth>
                <AccountPage />
              </RequireAuth>
            ),
          },
          {
            path: 'orders',
            element: (
              <RequireAuth roles={['BUYER']}>
                <OrderListPage basePath="/account/orders" title={t('orders.title')} />
              </RequireAuth>
            ),
          },
          {
            path: 'orders/:id',
            element: (
              <RequireAuth>
                <OrderDetailPage />
              </RequireAuth>
            ),
          },
          {
            path: 'addresses',
            element: (
              <RequireAuth roles={['BUYER']}>
                <AddressesPage />
              </RequireAuth>
            ),
          },
        ],
      },
      {
        path: 'seller',
        element: (
          <RequireAuth roles={['SELLER']}>
            <SideLayout title={t('seller.title')} links={sellerLinks()} />
          </RequireAuth>
        ),
        children: [
          { index: true, element: <SellerProductsPage /> },
          { path: 'products', element: <SellerProductsPage /> },
          { path: 'products/new', element: <ProductEditorPage /> },
          { path: 'products/:id', element: <ProductEditorPage /> },
          { path: 'orders', element: <OrderListPage basePath="/seller/orders" title={t('seller.orders')} /> },
          { path: 'orders/:id', element: <OrderDetailPage /> },
        ],
      },
      {
        path: 'admin',
        element: (
          <RequireAuth roles={['ADMIN']}>
            <SideLayout title={t('admin.title')} links={adminLinks()} />
          </RequireAuth>
        ),
        children: [
          { index: true, element: <AdminDashboardPage /> },
          { path: 'orders', element: <OrderListPage basePath="/admin/orders" title={t('admin.orders')} /> },
          { path: 'orders/:id', element: <OrderDetailPage /> },
          { path: 'products', element: <SellerProductsPage basePath="/admin/products" title={t('admin.products')} /> },
          { path: 'products/new', element: <ProductEditorPage basePath="/admin/products" /> },
          { path: 'products/:id', element: <ProductEditorPage basePath="/admin/products" /> },
          { path: 'users', element: <AdminUsersPage /> },
          { path: 'coupons', element: <AdminCouponsPage /> },
          { path: 'categories', element: <AdminCategoriesPage /> },
          { path: 'audit-logs', element: <AdminAuditPage /> },
        ],
      },
      { path: '403', element: <ForbiddenPage /> },
      { path: '*', element: <NotFoundPage /> },
    ],
  },
];
