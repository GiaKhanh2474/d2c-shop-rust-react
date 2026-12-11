// Composite components shared by several pages.

import { useState, type FormEvent } from 'react';
import { Link } from 'react-router';

import type { AddressInput, Order, OrderEvent, OrderStatus, ProductSummary, Quote } from '../api/types';
import { t, hasMessage } from '../i18n';
import { formatCount, formatDateTime } from '../lib/format';
import { collectErrors, validateLength, validatePhone } from '../lib/validation';
import { Badge, Button, Price, PriceRange, RatingStars, TextField } from './ui';

export const PLACEHOLDER_IMAGE = '/img/placeholder/default.svg';

export function ProductCard({ product }: { product: ProductSummary }) {
  return (
    <Link className="product-card" to={`/p/${product.slug}`}>
      <img src={product.thumbnail_url ?? PLACEHOLDER_IMAGE} alt={product.name} loading="lazy" width={400} height={300} />
      <div className="product-card__body">
        <span className="product-card__name">{product.name}</span>
        <PriceRange min={product.min_price_vnd} max={product.max_price_vnd} />
        <div className="product-card__meta">
          {product.rating_count > 0 ? <RatingStars value={product.rating_avg} count={product.rating_count} /> : <span />}
          <span>{t('product.sold', { n: formatCount(product.sold_count) })}</span>
        </div>
        {!product.in_stock && <Badge tone="warning">{t('product.outOfStock')}</Badge>}
      </div>
    </Link>
  );
}

export function ProductGridSkeleton({ count = 10 }: { count?: number }) {
  return (
    <div className="grid" aria-busy="true">
      <span className="sr-only">{t('common.loading')}</span>
      {Array.from({ length: count }, (_, i) => (
        <div key={i} className="product-card" aria-hidden="true">
          <div className="thumb skeleton" />
          <div className="product-card__body">
            <div className="skeleton" style={{ height: 14 }} />
            <div className="skeleton" style={{ height: 14, width: '60%' }} />
          </div>
        </div>
      ))}
    </div>
  );
}

const STATUS_TONE: Record<OrderStatus, 'neutral' | 'success' | 'warning' | 'danger' | 'info'> = {
  PENDING: 'warning',
  PAID: 'info',
  SHIPPED: 'info',
  DELIVERED: 'success',
  CANCELLED: 'danger',
};

export function OrderStatusBadge({ status }: { status: OrderStatus }) {
  return <Badge tone={STATUS_TONE[status]}>{t(`status.${status}`)}</Badge>;
}

export function eventLabel(event: OrderEvent): string {
  const key = `event.${event.type}`;
  return hasMessage(key) ? t(key) : event.type;
}

export function OrderTimeline({ events }: { events: OrderEvent[] }) {
  return (
    <ol className="timeline">
      {events.map((event, i) => (
        <li key={`${event.type}-${i}`}>
          <strong>{eventLabel(event)}</strong>
          {event.to_status && (
            <>
              {' '}
              <OrderStatusBadge status={event.to_status} />
            </>
          )}
          <div className="small muted">{formatDateTime(event.created_at)}</div>
          {event.note && <div className="small">{event.note}</div>}
        </li>
      ))}
    </ol>
  );
}

export function OrderSummary({ quote }: { quote: Pick<Quote, 'subtotal_vnd' | 'discount_vnd' | 'shipping_fee_vnd' | 'total_vnd'> }) {
  return (
    <dl>
      <dt>{t('checkout.subtotal')}</dt>
      <dd>
        <Price value={quote.subtotal_vnd} />
      </dd>
      {quote.discount_vnd > 0 && (
        <>
          <dt>{t('checkout.discount')}</dt>
          <dd>
            −<Price value={quote.discount_vnd} />
          </dd>
        </>
      )}
      <dt>{t('checkout.shipping')}</dt>
      <dd>{quote.shipping_fee_vnd === 0 ? t('checkout.free') : <Price value={quote.shipping_fee_vnd} />}</dd>
      <dt className="total">{t('checkout.total')}</dt>
      <dd className="total">
        <Price value={quote.total_vnd} />
      </dd>
    </dl>
  );
}

export function OrderItemsTable({ order }: { order: Order }) {
  return (
    <div className="table-wrap">
      <table className="table">
        <thead>
          <tr>
            <th scope="col">{t('checkout.items')}</th>
            <th scope="col" className="num">
              {t('cart.unitPrice')}
            </th>
            <th scope="col" className="num">
              {t('product.quantity')}
            </th>
            <th scope="col" className="num">
              {t('cart.lineTotal')}
            </th>
          </tr>
        </thead>
        <tbody>
          {order.items.map((item) => (
            <tr key={item.variant_id}>
              <td>
                {item.product_name}
                <div className="xs muted">{[item.size, item.color, item.sku].filter(Boolean).join(' · ')}</div>
              </td>
              <td className="num">
                <Price value={item.unit_price_vnd} />
              </td>
              <td className="num">{item.quantity}</td>
              <td className="num">
                <Price value={item.line_total_vnd} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const EMPTY_ADDRESS: AddressInput = { recipient_name: '', phone: '', line1: '', ward: '', district: '', province: '', is_default: false };

type AddressField = 'recipient_name' | 'phone' | 'line1' | 'ward' | 'district' | 'province';

export function validateAddress(value: AddressInput) {
  return collectErrors<AddressField>({
    recipient_name: validateLength(value.recipient_name, 1, 100),
    phone: validatePhone(value.phone),
    line1: validateLength(value.line1, 1, 200),
    ward: validateLength(value.ward, 1, 100),
    district: validateLength(value.district, 1, 100),
    province: validateLength(value.province, 1, 100),
  });
}

export function AddressForm({
  initial,
  submitting,
  onSubmit,
  onCancel,
}: {
  initial?: AddressInput;
  submitting: boolean;
  onSubmit: (value: AddressInput) => void;
  onCancel?: () => void;
}) {
  const [value, setValue] = useState<AddressInput>(initial ?? EMPTY_ADDRESS);
  const [errors, setErrors] = useState<Partial<Record<AddressField, string>>>({});
  const set = (field: keyof AddressInput) => (e: { target: { value: string; checked?: boolean } }) =>
    setValue((v) => ({ ...v, [field]: field === 'is_default' ? Boolean(e.target.checked) : e.target.value }));
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const found = validateAddress(value);
    setErrors(found);
    if (Object.keys(found).length === 0) onSubmit({ ...value, phone: value.phone.trim().replace(/[ .]/g, '') });
  };
  return (
    <form onSubmit={submit} noValidate className="stack">
      <div className="form-grid">
        <TextField label={t('address.recipient')} value={value.recipient_name} onChange={set('recipient_name')} error={errors.recipient_name} required autoComplete="name" maxLength={100} />
        <TextField label={t('address.phone')} value={value.phone} onChange={set('phone')} error={errors.phone} required autoComplete="tel" inputMode="tel" />
        <TextField label={t('address.line1')} value={value.line1} onChange={set('line1')} error={errors.line1} required fieldClassName="full" autoComplete="street-address" maxLength={200} />
        <TextField label={t('address.ward')} value={value.ward} onChange={set('ward')} error={errors.ward} required maxLength={100} />
        <TextField label={t('address.district')} value={value.district} onChange={set('district')} error={errors.district} required maxLength={100} />
        <TextField label={t('address.province')} value={value.province} onChange={set('province')} error={errors.province} required fieldClassName="full" maxLength={100} />
      </div>
      <label className="checkbox">
        <input type="checkbox" checked={value.is_default} onChange={set('is_default')} />
        {t('address.default')}
      </label>
      <div className="row">
        <Button type="submit" loading={submitting}>
          {t('common.save')}
        </Button>
        {onCancel && (
          <Button variant="secondary" onClick={onCancel}>
            {t('common.cancel')}
          </Button>
        )}
      </div>
    </form>
  );
}

export function formatAddress(a: Pick<AddressInput, 'line1' | 'ward' | 'district' | 'province'>): string {
  return [a.line1, a.ward, a.district, a.province].filter(Boolean).join(', ');
}
