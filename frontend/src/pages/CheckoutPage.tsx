import { useEffect, useState, type FormEvent } from 'react';
import { Link, useNavigate } from 'react-router';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { addressApi, orderApi } from '../api/endpoints';
import type { AddressInput, Order } from '../api/types';
import { keys, useCart } from '../app/queries';
import { AddressForm, OrderSummary, formatAddress } from '../components/domain';
import { Badge, Button, EmptyState, ErrorState, InlineError, LoadingBlock, Price, TextField } from '../components/ui';
import { t } from '../i18n';
import { isApiError } from '../lib/errors';
import { newIdempotencyKey } from '../lib/idempotency';
import { normalizeCoupon, validateCoupon } from '../lib/validation';
import { usePageTitle } from './StatusPages';

/** Sends the buyer to the gateway's HTTPS checkout page (or the in-app fake gateway). */
export function goToPayment(url: string) {
  const target = new URL(url, window.location.origin);
  if (target.protocol !== 'https:' && target.origin !== window.location.origin) throw new Error('insecure payment url');
  window.location.assign(target.toString());
}

export function CheckoutPage() {
  usePageTitle(t('checkout.title'));
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const cart = useCart();
  const addresses = useQuery({ queryKey: keys.addresses, queryFn: addressApi.list });
  const [addressId, setAddressId] = useState<string | null>(null);
  const [couponDraft, setCouponDraft] = useState('');
  const [coupon, setCoupon] = useState<string | undefined>(undefined);
  const [couponError, setCouponError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  // One key per checkout visit: retries of the same submission replay the original order.
  const [orderKey] = useState(newIdempotencyKey);
  const [payKey] = useState(newIdempotencyKey);

  useEffect(() => {
    if (addressId || !addresses.data?.length) return;
    setAddressId((addresses.data.find((a) => a.is_default) ?? addresses.data[0])?.id ?? null);
  }, [addresses.data, addressId]);

  const quote = useQuery({
    queryKey: ['quote', addressId, coupon, cart.data?.subtotal_vnd],
    queryFn: () => orderApi.quote(addressId as string, coupon),
    enabled: Boolean(addressId) && (cart.data?.items.length ?? 0) > 0,
    retry: false,
  });

  useEffect(() => {
    if (coupon && quote.error && isApiError(quote.error, 'COUPON_INVALID')) {
      setCouponError(t('error.COUPON_INVALID'));
      setCoupon(undefined);
    }
  }, [quote.error, coupon]);

  const createAddress = useMutation({
    mutationFn: (input: AddressInput) => addressApi.create(input),
    onSuccess: (address) => {
      queryClient.invalidateQueries({ queryKey: keys.addresses });
      setAddressId(address.id);
      setAdding(false);
    },
  });

  const place = useMutation({
    mutationFn: async () => {
      const order: Order = await orderApi.place(addressId as string, coupon, orderKey);
      queryClient.invalidateQueries({ queryKey: keys.cart });
      queryClient.setQueryData(keys.order(order.id), order);
      try {
        const payment = await orderApi.pay(order.id, payKey);
        return { order, redirect: payment.redirect_url };
      } catch {
        return { order, redirect: null };
      }
    },
    onSuccess: ({ order, redirect }) => {
      if (redirect) goToPayment(redirect);
      else navigate(`/account/orders/${order.id}`);
    },
  });

  if (cart.isPending || addresses.isPending) return <LoadingBlock lines={8} />;
  if (cart.isError) return <ErrorState error={cart.error} onRetry={() => cart.refetch()} />;
  if (addresses.isError) return <ErrorState error={addresses.error} onRetry={() => addresses.refetch()} />;
  if (cart.data.items.length === 0 && !place.isSuccess) {
    return (
      <EmptyState
        title={t('cart.empty')}
        action={
          <Link to="/" className="btn btn--primary">
            {t('cart.shopNow')}
          </Link>
        }
      />
    );
  }

  const applyCoupon = (e: FormEvent) => {
    e.preventDefault();
    const err = validateCoupon(couponDraft);
    setCouponError(err);
    if (!err) setCoupon(normalizeCoupon(couponDraft) || undefined);
  };

  return (
    <>
      <h1>{t('checkout.title')}</h1>
      <div className="two-col">
        <div className="stack">
          <section className="card stack" aria-labelledby="addr-title">
            <h2 id="addr-title">{t('checkout.address')}</h2>
            {addresses.data.length === 0 && !adding && <p className="muted">{t('checkout.noAddress')}</p>}
            <div role="radiogroup" aria-labelledby="addr-title" className="stack">
              {addresses.data.map((a) => (
                <label key={a.id} className="address-option">
                  <input type="radio" name="address" checked={addressId === a.id} onChange={() => setAddressId(a.id)} />
                  <span>
                    <strong>{a.recipient_name}</strong> · {a.phone} {a.is_default && <Badge tone="info">{t('address.isDefault')}</Badge>}
                    <br />
                    <span className="small muted">{formatAddress(a)}</span>
                  </span>
                </label>
              ))}
            </div>
            {adding || addresses.data.length === 0 ? (
              <>
                <AddressForm submitting={createAddress.isPending} onSubmit={(v) => createAddress.mutate(v)} onCancel={addresses.data.length > 0 ? () => setAdding(false) : undefined} />
                <InlineError error={createAddress.error} />
              </>
            ) : (
              <div>
                <Button variant="secondary" onClick={() => setAdding(true)}>
                  {t('checkout.addAddress')}
                </Button>
              </div>
            )}
          </section>
          <section className="card" aria-labelledby="items-title">
            <h2 id="items-title">{t('checkout.items')}</h2>
            {cart.data.items.map((item) => (
              <div key={item.id} className="spread small" style={{ padding: '8px 0', borderBottom: '1px solid var(--color-border)' }}>
                <span>
                  {item.product_name}
                  <span className="muted"> · {[item.size, item.color].filter(Boolean).join(' · ')}</span> × {item.quantity}
                </span>
                <Price value={item.line_total_vnd} />
              </div>
            ))}
          </section>
        </div>
        <aside className="card summary stack">
          <form onSubmit={applyCoupon} noValidate className="stack">
            <TextField
              label={t('checkout.coupon')}
              value={couponDraft}
              maxLength={40}
              onChange={(e) => setCouponDraft(e.target.value.toUpperCase())}
              error={couponError}
              autoComplete="off"
            />
            <div className="row">
              <Button type="submit" variant="secondary" size="sm">
                {t('checkout.applyCoupon')}
              </Button>
              {coupon && (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setCoupon(undefined);
                    setCouponDraft('');
                  }}
                >
                  {t('checkout.removeCoupon')}
                </Button>
              )}
            </div>
          </form>
          {quote.isFetching && !quote.data ? (
            <LoadingBlock lines={4} />
          ) : quote.data ? (
            <OrderSummary quote={quote.data} />
          ) : quote.isError && !isApiError(quote.error, 'COUPON_INVALID') ? (
            <InlineError error={quote.error} />
          ) : null}
          {place.error &&
            (isApiError(place.error, 'OUT_OF_STOCK') ? (
              <p className="alert alert--danger" role="alert">
                {t('checkout.outOfStock')} <Link to="/cart">{t('cart.title')}</Link>
              </p>
            ) : (
              <InlineError error={place.error} />
            ))}
          <Button size="lg" block loading={place.isPending} disabled={!addressId || !quote.data || place.isSuccess} onClick={() => place.mutate()}>
            {place.isPending ? t('checkout.placing') : place.isSuccess ? t('checkout.redirecting') : t('checkout.placeOrder')}
          </Button>
        </aside>
      </div>
    </>
  );
}
