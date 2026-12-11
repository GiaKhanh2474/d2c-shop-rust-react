import { Link } from 'react-router';
import { useMutation, useQueryClient } from '@tanstack/react-query';

import { cartApi } from '../api/endpoints';
import type { Cart, CartItem } from '../api/types';
import { keys, useCart } from '../app/queries';
import { PLACEHOLDER_IMAGE } from '../components/domain';
import { Button, EmptyState, ErrorState, InlineError, LoadingBlock, Price, QuantityStepper } from '../components/ui';
import { t } from '../i18n';
import { LIMITS } from '../lib/validation';
import { usePageTitle } from './StatusPages';

function CartLine({ item }: { item: CartItem }) {
  const queryClient = useQueryClient();
  const onSuccess = (cart: Cart) => queryClient.setQueryData(keys.cart, cart);
  const setQty = useMutation({ mutationFn: (quantity: number) => cartApi.setQuantity(item.id, quantity), onSuccess });
  const remove = useMutation({ mutationFn: () => cartApi.remove(item.id), onSuccess });
  const overStock = item.quantity > item.available_stock;
  const busy = setQty.isPending || remove.isPending;
  return (
    <div className="cart-line">
      <img src={item.thumbnail_url ?? PLACEHOLDER_IMAGE} alt="" width={80} height={60} />
      <div>
        <Link to={`/p/${item.product_slug}`}>{item.product_name}</Link>
        <div className="xs muted">{[item.size, item.color].filter(Boolean).join(' · ')}</div>
        {item.available_stock === 0 ? (
          <div className="field__error">{t('cart.unavailable')}</div>
        ) : (
          overStock && <div className="field__error">{t('cart.overStock', { n: item.available_stock })}</div>
        )}
        <InlineError error={setQty.error ?? remove.error} />
      </div>
      <div className="cart-line__unit num">
        <Price value={item.unit_price_vnd} />
      </div>
      <QuantityStepper
        value={item.quantity}
        max={Math.max(1, Math.min(LIMITS.maxQuantity, Math.max(item.available_stock, 1)))}
        onChange={(q) => setQty.mutate(q)}
        disabled={busy}
      />
      <div className="num">
        <Price value={item.line_total_vnd} />
      </div>
      <Button variant="ghost" size="sm" aria-label={t('cart.remove', { name: item.product_name })} loading={remove.isPending} onClick={() => remove.mutate()}>
        {t('common.delete')}
      </Button>
    </div>
  );
}

export function CartPage() {
  usePageTitle(t('cart.title'));
  const cart = useCart();
  if (cart.isPending) return <LoadingBlock lines={6} />;
  if (cart.isError) return <ErrorState error={cart.error} onRetry={() => cart.refetch()} />;
  const { items, subtotal_vnd } = cart.data;
  if (items.length === 0) {
    return (
      <EmptyState
        title={t('cart.empty')}
        description={t('cart.emptyHint')}
        action={
          <Link to="/" className="btn btn--primary">
            {t('cart.shopNow')}
          </Link>
        }
      />
    );
  }
  const blocked = items.some((i) => i.quantity > i.available_stock);
  return (
    <>
      <h1>{t('cart.title')}</h1>
      <div className="two-col">
        <section className="card" aria-label={t('cart.title')}>
          {items.map((item) => (
            <CartLine key={item.id} item={item} />
          ))}
        </section>
        <aside className="card summary">
          <dl>
            <dt className="total">{t('cart.subtotal')}</dt>
            <dd className="total">
              <Price value={subtotal_vnd} />
            </dd>
          </dl>
          {blocked ? (
            <Button size="lg" block disabled>
              {t('cart.checkout')}
            </Button>
          ) : (
            <Link to="/checkout" className="btn btn--primary btn--lg btn--block">
              {t('cart.checkout')}
            </Link>
          )}
        </aside>
      </div>
    </>
  );
}
