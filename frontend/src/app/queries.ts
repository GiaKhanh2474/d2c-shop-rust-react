// Shared TanStack Query keys and hooks.

import { QueryClient, useQuery } from '@tanstack/react-query';

import { ApiError } from '../api/client';
import { cartApi, catalogApi } from '../api/endpoints';
import type { Category } from '../api/types';
import { useAuth } from './auth';

export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        refetchOnWindowFocus: false,
        retry: (count, error) => {
          if (error instanceof ApiError && error.status > 0 && error.status < 500) return false;
          return count < 2;
        },
      },
      mutations: { retry: false },
    },
  });
}

export const keys = {
  categories: ['categories'] as const,
  products: (query: object) => ['products', query] as const,
  product: (slug: string) => ['product', slug] as const,
  reviews: (productId: string, page: number) => ['reviews', productId, page] as const,
  cart: ['cart'] as const,
  addresses: ['addresses'] as const,
  orders: (query: object) => ['orders', query] as const,
  order: (id: string) => ['order', id] as const,
  sellerProducts: (query: object) => ['seller-products', query] as const,
  sellerProduct: (id: string) => ['seller-product', id] as const,
  dashboard: ['dashboard'] as const,
  users: (query: object) => ['users', query] as const,
  audit: (query: object) => ['audit', query] as const,
  coupons: ['coupons'] as const,
};

export function useCategories() {
  return useQuery({ queryKey: keys.categories, queryFn: catalogApi.categories, staleTime: 5 * 60_000 });
}

export function useCart() {
  const { user } = useAuth();
  return useQuery({ queryKey: keys.cart, queryFn: cartApi.get, enabled: user?.role === 'BUYER' });
}

export interface CategoryNode extends Category {
  children: Category[];
}

export function categoryTree(categories: Category[]): CategoryNode[] {
  const roots = categories.filter((c) => c.parent_id === null);
  return roots.map((root) => ({ ...root, children: categories.filter((c) => c.parent_id === root.id) }));
}
