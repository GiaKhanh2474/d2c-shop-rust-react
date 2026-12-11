// Order list and detail, shared by buyers (/account/orders), sellers (/seller/orders) and admins
// (/admin/orders). The server scopes the list by role; actions shown here mirror the state machine.

import { useEffect, useState } from 'react';
import { Link, useParams, useSearchParams } from 'react-router';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { orderApi } from '../api/endpoints';
import type { Order, OrderStatus } from '../api/types';
import { useAuth } from '../app/auth';
import { keys } from '../app/queries';
import { OrderItemsTable, OrderStatusBadge, OrderSummary, OrderTimeline, formatAddress } from '../components/domain';
import { Button, ConfirmDialog, EmptyState, ErrorState, InlineError, LoadingBlock, Pagination, Price, SelectField } from '../components/ui';
import { t } from '../i18n';
import { isApiError } from '../lib/errors';
import { formatCountdown, formatDateTime } from '../lib/format';
import { newIdempotencyKey } from '../lib/idempotency';
import { goToPayment } from './CheckoutPage';
import { NotFoundPage, usePageTitle } from './StatusPages';

const STATUSES: OrderStatus[] = ['PENDING', 'PAID', 'SHIPPED', 'DELIVERED', 'CANCELLED'];

export function OrderListPage({ basePath, title }: { basePath: string; title: string }) {
  usePageTitle(title);
  const { user } = useAuth();
  const [params, setParams] = useSearchParams();
  const status = STATUSES.find((s) => s === params.get('status'));
  const page = Number(params.get('page') ?? '1') || 1;
  const query = { status, page, page_size: 20 };
  const orders = useQuery({ queryKey: keys.orders(query), queryFn: () => orderApi.list(query), placeholderData: keepPreviousData });
  const setFilter = (next: Record<string, string | undefined>) => {
    const p = new URLSearchParams(params);
    for (const [k, v] of Object.entries(next)) {
      if (v) p.set(k, v);
      else p.delete(k);
    }
    setParams(p);
  };
  return (
    <>
      <div className="toolbar">
        <h1 style={{ marginBottom: 0 }}>{title}</h1>
        <SelectField label={t('orders.status')} value={status ?? ''} onChange={(e) => setFilter({ status: e.target.value || undefined, page: undefined })}>
          <option value="">{t('common.all')}</option>
          {STATUSES.map((s) => (
            <option key={s} value={s}>
              {t(`status.${s}`)}
            </option>
          ))}
        </SelectField>
      </div>
      {orders.isPending ? (
        <LoadingBlock lines={6} />
      ) : orders.isError ? (
        <ErrorState error={orders.error} onRetry={() => orders.refetch()} />
      ) : orders.data.items.length === 0 ? (
        <EmptyState
          title={user?.role === 'BUYER' ? t('orders.empty') : t('seller.noOrders')}
          action={
            user?.role === 'BUYER' && !status ? (
              <Link to="/" className="btn btn--primary">
                {t('cart.shopNow')}
              </Link>
            ) : undefined
          }
        />
      ) : (
        <>
          <div className="table-wrap card" style={{ padding: 0 }}>
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">{t('orders.code')}</th>
                  <th scope="col">{t('orders.date')}</th>
                  <th scope="col">{t('checkout.items')}</th>
                  <th scope="col" className="num">
                    {t('orders.total')}
                  </th>
                  <th scope="col">{t('orders.status')}</th>
                  <th scope="col">
                    <span className="sr-only">{t('common.actions')}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {orders.data.items.map((o) => (
                  <tr key={o.id}>
                    <td>{o.code}</td>
                    <td>{formatDateTime(o.created_at)}</td>
                    <td>
                      {o.items[0]?.product_name}
                      {o.items.length > 1 && <span className="muted"> +{o.items.length - 1}</span>}
                    </td>
                    <td className="num">
                      <Price value={o.total_vnd} />
                    </td>
                    <td>
                      <OrderStatusBadge status={o.status} />
                    </td>
                    <td>
                      <Link to={`${basePath}/${o.id}`}>{t('orders.view')}</Link>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <Pagination page={orders.data.page} pageSize={orders.data.page_size} total={orders.data.total} onPage={(p) => setFilter({ page: String(p) })} />
        </>
      )}
    </>
  );
}

function Countdown({ until }: { until: string }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);
  return <>{formatCountdown(new Date(until).getTime() - now)}</>;
}

function OrderActions({ order }: { order: Order }) {
  const { user } = useAuth();
  const queryClient = useQueryClient();
  const [confirmCancel, setConfirmCancel] = useState(false);
  const [keysFor] = useState(() => ({ cancel: newIdempotencyKey(), pay: newIdempotencyKey(), ship: newIdempotencyKey(), deliver: newIdempotencyKey() }));
  const done = (next: Order) => {
    queryClient.setQueryData(keys.order(next.id), next);
    queryClient.invalidateQueries({ queryKey: ['orders'] });
  };
  const cancel = useMutation({
    mutationFn: () => orderApi.cancel(order.id, keysFor.cancel),
    onSuccess: (next) => {
      setConfirmCancel(false);
      done(next);
    },
  });
  const pay = useMutation({ mutationFn: () => orderApi.pay(order.id, keysFor.pay), onSuccess: (p) => goToPayment(p.redirect_url) });
  const advance = useMutation({
    mutationFn: (status: 'SHIPPED' | 'DELIVERED') => orderApi.advance(order.id, status, status === 'SHIPPED' ? keysFor.ship : keysFor.deliver),
    onSuccess: done,
  });
  if (!user) return null;
  const isBuyer = user.role === 'BUYER';
  const canManage = user.role === 'SELLER' || user.role === 'ADMIN';
  // Mirrors application/orders.rs: buyers cancel PENDING; admins cancel PENDING or PAID; sellers never.
  const canCancel = (isBuyer && order.status === 'PENDING') || (user.role === 'ADMIN' && (order.status === 'PENDING' || order.status === 'PAID'));
  return (
    <div className="stack">
      <div className="row">
        {isBuyer && order.status === 'PENDING' && (
          <Button loading={pay.isPending} onClick={() => pay.mutate()}>
            {t('order.pay')}
          </Button>
        )}
        {canManage && order.status === 'PAID' && (
          <Button loading={advance.isPending} onClick={() => advance.mutate('SHIPPED')}>
            {t('order.markShipped')}
          </Button>
        )}
        {canManage && order.status === 'SHIPPED' && (
          <Button loading={advance.isPending} onClick={() => advance.mutate('DELIVERED')}>
            {t('order.markDelivered')}
          </Button>
        )}
        {canCancel && (
          <Button variant="secondary" onClick={() => setConfirmCancel(true)}>
            {t('order.cancel')}
          </Button>
        )}
      </div>
      <InlineError error={pay.error ?? advance.error ?? cancel.error} />
      {confirmCancel && (
        <ConfirmDialog
          title={t('order.cancel')}
          body={t('order.cancelConfirm', { code: order.code })}
          confirmLabel={t('order.cancel')}
          danger
          loading={cancel.isPending}
          onConfirm={() => cancel.mutate()}
          onCancel={() => setConfirmCancel(false)}
        />
      )}
    </div>
  );
}

export function OrderDetailPage() {
  const { id = '' } = useParams();
  const [params] = useSearchParams();
  const paymentResult = params.get('payment');
  const order = useQuery({
    queryKey: keys.order(id),
    queryFn: () => orderApi.get(id),
    // After returning from the gateway, poll briefly until the webhook marks the order paid.
    refetchInterval: (q) => (paymentResult === 'success' && q.state.data?.status === 'PENDING' ? 2000 : false),
  });
  usePageTitle(order.data ? t('order.title', { code: order.data.code }) : t('orders.title'));
  if (order.isPending) return <LoadingBlock lines={8} />;
  if (order.isError) {
    if (isApiError(order.error, 'NOT_FOUND') || isApiError(order.error, 'VALIDATION_FAILED')) return <NotFoundPage />;
    return <ErrorState error={order.error} onRetry={() => order.refetch()} />;
  }
  const o = order.data;
  return (
    <div className="stack">
      <div className="spread">
        <h1 style={{ marginBottom: 0 }}>{t('order.title', { code: o.code })}</h1>
        <OrderStatusBadge status={o.status} />
      </div>
      {paymentResult === 'success' &&
        (o.status === 'PENDING' ? (
          <p className="alert" role="status">
            {t('order.paymentPending')}
          </p>
        ) : o.status !== 'CANCELLED' ? (
          <p className="alert alert--success" role="status">
            {t('order.paymentSuccess')}
          </p>
        ) : null)}
      {(paymentResult === 'fail' || paymentResult === 'cancel') && o.status === 'PENDING' && (
        <p className="alert alert--danger" role="alert">
          {t('order.paymentFail')}
        </p>
      )}
      {o.status === 'PENDING' && o.expires_at && (
        <p className="alert alert--warning">
          {t('order.expiresInPrefix')} <strong><Countdown until={o.expires_at} /></strong>
        </p>
      )}
      <OrderActions order={o} />
      <div className="two-col">
        <section className="card stack">
          <OrderItemsTable order={o} />
          <div className="summary">
            <OrderSummary quote={o} />
            {o.coupon_code && <p className="small muted">{t('checkout.coupon')}: {o.coupon_code}</p>}
          </div>
        </section>
        <aside className="stack">
          <section className="card">
            <h2>{t('order.shippingTo')}</h2>
            <p>
              <strong>{o.shipping_address.recipient_name}</strong> · {o.shipping_address.phone}
              <br />
              <span className="small muted">{formatAddress(o.shipping_address)}</span>
            </p>
          </section>
          <section className="card">
            <h2>{t('order.timeline')}</h2>
            <OrderTimeline events={o.events} />
          </section>
        </aside>
      </div>
    </div>
  );
}
