// Types mirroring docs/api/openapi.yaml. Money is always an integer number of VND.

export type Uuid = string;
export type Role = 'BUYER' | 'SELLER' | 'ADMIN';
export type OrderStatus = 'PENDING' | 'PAID' | 'SHIPPED' | 'DELIVERED' | 'CANCELLED';
export type ProductStatus = 'DRAFT' | 'ACTIVE' | 'ARCHIVED';
export type ProductSort = 'newest' | 'price_asc' | 'price_desc' | 'rating' | 'best_selling';
export type CouponKind = 'PERCENT' | 'FIXED';

export interface Page<T> {
  items: T[];
  page: number;
  page_size: number;
  total: number;
}

export interface ApiErrorBody {
  error: { code: string; message: string; details?: Record<string, unknown> | null; request_id: string };
}

export interface User {
  id: Uuid;
  email: string;
  full_name: string;
  role: Role;
  is_active: boolean;
  created_at: string;
}

export interface AuthResponse {
  access_token: string;
  expires_in: number;
  user: User;
}

export interface Category {
  id: Uuid;
  parent_id: Uuid | null;
  name: string;
  slug: string;
}

export interface ProductSummary {
  id: Uuid;
  slug: string;
  name: string;
  thumbnail_url: string | null;
  min_price_vnd: number;
  max_price_vnd: number;
  rating_avg: number;
  rating_count: number;
  sold_count: number;
  in_stock: boolean;
}

export interface Variant {
  id: Uuid;
  sku: string;
  size: string | null;
  color: string | null;
  price_vnd: number;
  stock: number;
}

export interface ProductImage {
  url: string;
  alt: string;
  position: number;
}

export interface ProductDetail extends ProductSummary {
  description: string;
  status: ProductStatus;
  category: Category;
  seller_id: Uuid;
  variants: Variant[];
  images: ProductImage[];
}

export interface VariantInput {
  id?: Uuid;
  sku: string;
  size?: string | null;
  color?: string | null;
  price_vnd: number;
  stock: number;
}

export interface ProductInput {
  name: string;
  description: string;
  category_id: Uuid;
  status: ProductStatus;
  variants: VariantInput[];
  images: ProductImage[];
}

export interface ProductQuery {
  q?: string;
  category?: string;
  min_price?: number;
  max_price?: number;
  min_rating?: number;
  size?: string;
  color?: string;
  sort?: ProductSort;
  page?: number;
  page_size?: number;
}

export interface Review {
  id: Uuid;
  product_id: Uuid;
  user_id: Uuid;
  user_name: string;
  rating: number;
  content: string | null;
  created_at: string;
}

export interface CartItem {
  id: Uuid;
  variant_id: Uuid;
  product_id: Uuid;
  product_name: string;
  product_slug: string;
  thumbnail_url: string | null;
  size: string | null;
  color: string | null;
  quantity: number;
  unit_price_vnd: number;
  line_total_vnd: number;
  available_stock: number;
}

export interface Cart {
  items: CartItem[];
  subtotal_vnd: number;
}

export interface Address {
  id: Uuid;
  recipient_name: string;
  phone: string;
  line1: string;
  ward: string;
  district: string;
  province: string;
  is_default: boolean;
}

export type AddressInput = Omit<Address, 'id'>;

export interface Quote {
  subtotal_vnd: number;
  discount_vnd: number;
  shipping_fee_vnd: number;
  total_vnd: number;
  coupon_code: string | null;
}

export interface OrderItem {
  variant_id: Uuid;
  product_id: Uuid;
  seller_id: Uuid;
  product_name: string;
  sku: string;
  size: string | null;
  color: string | null;
  quantity: number;
  unit_price_vnd: number;
  line_total_vnd: number;
}

export interface OrderEvent {
  type: string;
  from_status: OrderStatus | null;
  to_status: OrderStatus | null;
  actor_id: Uuid | null;
  note: string | null;
  created_at: string;
}

export interface Order {
  id: Uuid;
  code: string;
  buyer_id: Uuid;
  status: OrderStatus;
  items: OrderItem[];
  subtotal_vnd: number;
  discount_vnd: number;
  shipping_fee_vnd: number;
  total_vnd: number;
  coupon_code: string | null;
  shipping_address: Address;
  events: OrderEvent[];
  expires_at: string | null;
  created_at: string;
}

export interface StartedPayment {
  payment_id: Uuid;
  provider: 'fake' | 'stripe' | 'vnpay';
  redirect_url: string;
}

export interface Coupon {
  id: Uuid;
  code: string;
  kind: CouponKind;
  value: number;
  min_order_vnd: number;
  max_discount_vnd: number | null;
  starts_at: string | null;
  ends_at: string | null;
  usage_limit: number | null;
  used_count: number;
  is_active: boolean;
}

export interface CouponInput {
  code: string;
  kind: CouponKind;
  value: number;
  min_order_vnd: number;
  max_discount_vnd?: number | null;
  starts_at?: string | null;
  ends_at?: string | null;
  usage_limit?: number | null;
}

export interface LowStockItem {
  variant_id: Uuid;
  product_name: string;
  sku: string;
  stock: number;
}

export interface Dashboard {
  orders_by_status: Record<OrderStatus, number>;
  revenue_today_vnd: number;
  revenue_7d_vnd: number;
  revenue_30d_vnd: number;
  low_stock: LowStockItem[];
}

export interface AuditLog {
  id: Uuid;
  actor_id: Uuid;
  actor_email: string;
  action: string;
  target_type: string;
  target_id: string | null;
  before: unknown;
  after: unknown;
  ip: string | null;
  created_at: string;
}
