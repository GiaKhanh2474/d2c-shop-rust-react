import { useState, type FormEvent } from 'react';
import { useSearchParams } from 'react-router';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { adminApi } from '../api/endpoints';
import type { CouponInput, CouponKind, OrderStatus, Role, User } from '../api/types';
import { useAuth } from '../app/auth';
import { categoryTree, keys, useCategories } from '../app/queries';
import { OrderStatusBadge } from '../components/domain';
import { Badge, Button, ConfirmDialog, EmptyState, ErrorState, InlineError, LoadingBlock, Modal, Pagination, Price, SelectField, TextField, useToast } from '../components/ui';
import { t } from '../i18n';
import { formatCount, formatDateTime, formatVnd } from '../lib/format';
import { collectErrors, normalizeCoupon, validateCoupon, validateEmail, validateIntRange, validateLength, validatePassword, LIMITS } from '../lib/validation';
import { usePageTitle } from './StatusPages';

const ROLES: Role[] = ['BUYER', 'SELLER', 'ADMIN'];
const ORDER_STATUSES: OrderStatus[] = ['PENDING', 'PAID', 'SHIPPED', 'DELIVERED', 'CANCELLED'];

function useListParams() {
  const [params, setParams] = useSearchParams();
  const update = (changes: Record<string, string | undefined>) => {
    const next = new URLSearchParams(params);
    for (const [k, v] of Object.entries(changes)) {
      if (v) next.set(k, v);
      else next.delete(k);
    }
    if (!('page' in changes)) next.delete('page');
    setParams(next);
  };
  return { params, update, page: Number(params.get('page') ?? '1') || 1 };
}

// ------------------------------------------------------------------ dashboard

export function AdminDashboardPage() {
  usePageTitle(t('admin.dashboard'));
  const dashboard = useQuery({ queryKey: keys.dashboard, queryFn: adminApi.dashboard, refetchInterval: 60_000 });
  if (dashboard.isPending) return <LoadingBlock lines={8} />;
  if (dashboard.isError) return <ErrorState error={dashboard.error} onRetry={() => dashboard.refetch()} />;
  const d = dashboard.data;
  return (
    <>
      <h1>{t('admin.dashboard')}</h1>
      <div className="stats">
        {[
          [t('admin.revenueToday'), d.revenue_today_vnd],
          [t('admin.revenue7d'), d.revenue_7d_vnd],
          [t('admin.revenue30d'), d.revenue_30d_vnd],
        ].map(([label, value]) => (
          <div key={label} className="stat">
            <div className="small muted">{label}</div>
            <div className="stat__value">{formatVnd(Number(value))}</div>
          </div>
        ))}
      </div>
      <section className="card section">
        <h2>{t('admin.ordersByStatus')}</h2>
        <div className="stats" style={{ marginBottom: 0 }}>
          {ORDER_STATUSES.map((s) => (
            <div key={s} className="stat">
              <OrderStatusBadge status={s} />
              <div className="stat__value">{formatCount(d.orders_by_status[s] ?? 0)}</div>
            </div>
          ))}
        </div>
      </section>
      <section className="card">
        <h2>{t('admin.lowStock')}</h2>
        {d.low_stock.length === 0 ? (
          <p className="muted">{t('admin.noLowStock')}</p>
        ) : (
          <div className="table-wrap">
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">{t('seller.name')}</th>
                  <th scope="col">{t('seller.sku')}</th>
                  <th scope="col" className="num">
                    {t('seller.stock')}
                  </th>
                </tr>
              </thead>
              <tbody>
                {d.low_stock.map((item) => (
                  <tr key={item.variant_id}>
                    <td>{item.product_name}</td>
                    <td>{item.sku}</td>
                    <td className="num">{item.stock === 0 ? <Badge tone="danger">{item.stock}</Badge> : <Badge tone="warning">{item.stock}</Badge>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </>
  );
}

// ------------------------------------------------------------------ users

function CreateUserForm({ onDone }: { onDone: () => void }) {
  const queryClient = useQueryClient();
  const toast = useToast();
  const [form, setForm] = useState({ email: '', full_name: '', password: '', role: 'SELLER' as Role });
  const [errors, setErrors] = useState<Partial<Record<'email' | 'full_name' | 'password', string>>>({});
  const create = useMutation({
    mutationFn: () => adminApi.createUser({ ...form, email: form.email.trim(), full_name: form.full_name.trim() }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      toast('success', t('admin.created'));
      onDone();
    },
  });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const found = collectErrors({ email: validateEmail(form.email), full_name: validateLength(form.full_name, 1, 100), password: validatePassword(form.password) });
    setErrors(found);
    if (Object.keys(found).length === 0) create.mutate();
  };
  return (
    <form className="stack" onSubmit={submit} noValidate>
      <TextField label={t('auth.fullName')} value={form.full_name} maxLength={100} onChange={(e) => setForm({ ...form, full_name: e.target.value })} error={errors.full_name} />
      <TextField label={t('auth.email')} type="email" value={form.email} onChange={(e) => setForm({ ...form, email: e.target.value })} error={errors.email} />
      <TextField
        label={t('auth.password')}
        type="password"
        autoComplete="new-password"
        value={form.password}
        maxLength={128}
        hint={t('auth.passwordHint')}
        onChange={(e) => setForm({ ...form, password: e.target.value })}
        error={errors.password}
      />
      <SelectField label={t('admin.role')} value={form.role} onChange={(e) => setForm({ ...form, role: e.target.value as Role })}>
        {ROLES.map((r) => (
          <option key={r} value={r}>
            {t(`role.${r}`)}
          </option>
        ))}
      </SelectField>
      {create.error && <InlineError error={create.error} />}
      <div className="row">
        <Button type="submit" loading={create.isPending}>
          {t('admin.createUser')}
        </Button>
        <Button variant="secondary" onClick={onDone}>
          {t('common.cancel')}
        </Button>
      </div>
    </form>
  );
}

type PendingChange = { user: User; kind: 'status' } | { user: User; kind: 'role'; role: Role };

export function AdminUsersPage() {
  usePageTitle(t('admin.users'));
  const { user: me } = useAuth();
  const queryClient = useQueryClient();
  const toast = useToast();
  const { params, update, page } = useListParams();
  const [q, setQ] = useState(params.get('q') ?? '');
  const [creating, setCreating] = useState(false);
  const [pending, setPending] = useState<PendingChange | null>(null);
  const role = ROLES.find((r) => r === params.get('role'));
  const query = { q: params.get('q') || undefined, role, page };
  const users = useQuery({ queryKey: keys.users(query), queryFn: () => adminApi.users(query), placeholderData: keepPreviousData });
  const apply = useMutation({
    mutationFn: (change: PendingChange) => (change.kind === 'status' ? adminApi.setStatus(change.user.id, !change.user.is_active) : adminApi.setRole(change.user.id, change.role)),
    onSuccess: () => {
      setPending(null);
      queryClient.invalidateQueries({ queryKey: ['users'] });
      toast('success', t('admin.updated'));
    },
  });

  return (
    <>
      <div className="toolbar">
        <h1 style={{ marginBottom: 0 }}>{t('admin.users')}</h1>
        <Button onClick={() => setCreating(true)}>{t('admin.createUser')}</Button>
      </div>
      <form
        className="row"
        style={{ marginBottom: 16, alignItems: 'flex-end' }}
        onSubmit={(e) => {
          e.preventDefault();
          update({ q: q.trim().slice(0, 100) || undefined });
        }}
      >
        <TextField label={t('admin.searchUsers')} type="search" value={q} maxLength={100} onChange={(e) => setQ(e.target.value)} />
        <SelectField label={t('admin.role')} value={role ?? ''} onChange={(e) => update({ role: e.target.value || undefined })}>
          <option value="">{t('common.all')}</option>
          {ROLES.map((r) => (
            <option key={r} value={r}>
              {t(`role.${r}`)}
            </option>
          ))}
        </SelectField>
        <Button type="submit" variant="secondary">
          {t('nav.search')}
        </Button>
      </form>
      {users.isPending ? (
        <LoadingBlock lines={6} />
      ) : users.isError ? (
        <ErrorState error={users.error} onRetry={() => users.refetch()} />
      ) : users.data.items.length === 0 ? (
        <EmptyState title={t('admin.noUsers')} />
      ) : (
        <>
          <div className="table-wrap card" style={{ padding: 0 }}>
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">{t('auth.fullName')}</th>
                  <th scope="col">{t('auth.email')}</th>
                  <th scope="col">{t('admin.role')}</th>
                  <th scope="col">{t('orders.status')}</th>
                  <th scope="col">{t('admin.createdAt')}</th>
                  <th scope="col">{t('common.actions')}</th>
                </tr>
              </thead>
              <tbody>
                {users.data.items.map((u) => {
                  const self = u.id === me?.id;
                  return (
                    <tr key={u.id}>
                      <td>{u.full_name}</td>
                      <td>{u.email}</td>
                      <td>
                        <label className="sr-only" htmlFor={`role-${u.id}`}>
                          {t('admin.role')}
                        </label>
                        <select
                          id={`role-${u.id}`}
                          className="input"
                          value={u.role}
                          disabled={self}
                          onChange={(e) => setPending({ user: u, kind: 'role', role: e.target.value as Role })}
                        >
                          {ROLES.map((r) => (
                            <option key={r} value={r}>
                              {t(`role.${r}`)}
                            </option>
                          ))}
                        </select>
                      </td>
                      <td>{u.is_active ? <Badge tone="success">{t('admin.active')}</Badge> : <Badge tone="danger">{t('admin.disabled')}</Badge>}</td>
                      <td>{formatDateTime(u.created_at)}</td>
                      <td>
                        <Button variant={u.is_active ? 'secondary' : 'primary'} size="sm" disabled={self} onClick={() => setPending({ user: u, kind: 'status' })}>
                          {u.is_active ? t('admin.disable') : t('admin.enable')}
                        </Button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <Pagination page={users.data.page} pageSize={users.data.page_size} total={users.data.total} onPage={(p) => update({ page: String(p) })} />
        </>
      )}
      {creating && (
        <Modal title={t('admin.createUser')} onClose={() => setCreating(false)}>
          <CreateUserForm onDone={() => setCreating(false)} />
        </Modal>
      )}
      {pending && (
        <ConfirmDialog
          title={t('common.confirm')}
          body={
            pending.kind === 'status'
              ? t(pending.user.is_active ? 'admin.disableConfirm' : 'admin.enableConfirm', { email: pending.user.email })
              : t('admin.roleConfirm', { email: pending.user.email, role: t(`role.${pending.role}`) })
          }
          confirmLabel={t('common.confirm')}
          danger={pending.kind === 'status' && pending.user.is_active}
          loading={apply.isPending}
          onConfirm={() => apply.mutate(pending)}
          onCancel={() => {
            apply.reset();
            setPending(null);
          }}
        />
      )}
      {apply.error && <InlineError error={apply.error} />}
    </>
  );
}

// ------------------------------------------------------------------ audit log

function toIsoStart(date: string, endOfDay: boolean): string | undefined {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) return undefined;
  // Dates are entered in Vietnam time (UTC+7).
  return new Date(`${date}T${endOfDay ? '23:59:59' : '00:00:00'}+07:00`).toISOString();
}

export function AdminAuditPage() {
  usePageTitle(t('admin.audit'));
  const { params, update, page } = useListParams();
  const [action, setAction] = useState(params.get('action') ?? '');
  const [from, setFrom] = useState(params.get('from') ?? '');
  const [to, setTo] = useState(params.get('to') ?? '');
  const query = {
    action: params.get('action') || undefined,
    from: toIsoStart(params.get('from') ?? '', false),
    to: toIsoStart(params.get('to') ?? '', true),
    page,
  };
  const logs = useQuery({ queryKey: keys.audit(query), queryFn: () => adminApi.auditLogs(query), placeholderData: keepPreviousData });
  return (
    <>
      <h1>{t('admin.audit')}</h1>
      <form
        className="row"
        style={{ marginBottom: 16, alignItems: 'flex-end' }}
        onSubmit={(e) => {
          e.preventDefault();
          update({ action: action.trim().toUpperCase() || undefined, from: from || undefined, to: to || undefined });
        }}
      >
        <TextField label={t('admin.action')} value={action} maxLength={64} onChange={(e) => setAction(e.target.value)} placeholder="USER_DISABLE" />
        <TextField label={t('admin.from')} type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
        <TextField label={t('admin.to')} type="date" value={to} onChange={(e) => setTo(e.target.value)} />
        <Button type="submit" variant="secondary">
          {t('search.apply')}
        </Button>
      </form>
      {logs.isPending ? (
        <LoadingBlock lines={6} />
      ) : logs.isError ? (
        <ErrorState error={logs.error} onRetry={() => logs.refetch()} />
      ) : logs.data.items.length === 0 ? (
        <EmptyState title={t('admin.noAudit')} />
      ) : (
        <>
          <div className="table-wrap card" style={{ padding: 0 }}>
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">{t('admin.time')}</th>
                  <th scope="col">{t('admin.actor')}</th>
                  <th scope="col">{t('admin.action')}</th>
                  <th scope="col">{t('admin.target')}</th>
                  <th scope="col">IP</th>
                </tr>
              </thead>
              <tbody>
                {logs.data.items.map((log) => (
                  <tr key={log.id}>
                    <td>{formatDateTime(log.created_at)}</td>
                    <td>{log.actor_email}</td>
                    <td>
                      <code>{log.action}</code>
                    </td>
                    <td>
                      {log.target_type}
                      {log.target_id && <div className="xs muted">{log.target_id}</div>}
                    </td>
                    <td>{log.ip ?? '—'}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <Pagination page={logs.data.page} pageSize={logs.data.page_size} total={logs.data.total} onPage={(p) => update({ page: String(p) })} />
        </>
      )}
    </>
  );
}

// ------------------------------------------------------------------ coupons

interface CouponDraft {
  code: string;
  kind: CouponKind;
  value: string;
  min_order_vnd: string;
  max_discount_vnd: string;
  usage_limit: string;
  starts_at: string;
  ends_at: string;
}

const EMPTY_COUPON: CouponDraft = { code: '', kind: 'PERCENT', value: '', min_order_vnd: '0', max_discount_vnd: '', usage_limit: '', starts_at: '', ends_at: '' };

/** Mirrors CouponInput::normalize in backend/src/domain/order.rs. */
export function validateCouponDraft(d: CouponDraft) {
  const errors = collectErrors({
    code: d.code.trim() ? validateCoupon(d.code) : t('validation.coupon'),
    value: d.kind === 'PERCENT' ? validateIntRange(d.value, 1, 100) : validateIntRange(d.value, 1, LIMITS.maxPriceVnd),
    min_order_vnd: validateIntRange(d.min_order_vnd || '0', 0, LIMITS.maxPriceVnd),
    max_discount_vnd: d.max_discount_vnd ? validateIntRange(d.max_discount_vnd, 0, LIMITS.maxPriceVnd) : null,
    usage_limit: d.usage_limit ? validateIntRange(d.usage_limit, 1, 1_000_000_000) : null,
    ends_at: d.starts_at && d.ends_at && new Date(d.starts_at) >= new Date(d.ends_at) ? t('validation.endsAfterStarts') : null,
  });
  return errors;
}

function toCouponInput(d: CouponDraft): CouponInput {
  const local = (v: string) => (v ? new Date(`${v}:00+07:00`).toISOString() : null);
  return {
    code: normalizeCoupon(d.code),
    kind: d.kind,
    value: Number(d.value),
    min_order_vnd: Number(d.min_order_vnd || '0'),
    max_discount_vnd: d.max_discount_vnd ? Number(d.max_discount_vnd) : null,
    usage_limit: d.usage_limit ? Number(d.usage_limit) : null,
    starts_at: local(d.starts_at),
    ends_at: local(d.ends_at),
  };
}

function CouponForm({ onDone }: { onDone: () => void }) {
  const queryClient = useQueryClient();
  const toast = useToast();
  const [d, setD] = useState<CouponDraft>(EMPTY_COUPON);
  const [errors, setErrors] = useState<Partial<Record<keyof CouponDraft, string>>>({});
  const create = useMutation({
    mutationFn: () => adminApi.createCoupon(toCouponInput(d)),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: keys.coupons });
      toast('success', t('admin.created'));
      onDone();
    },
  });
  const set = (key: keyof CouponDraft, digits = false) => (e: { target: { value: string } }) =>
    setD((cur) => ({ ...cur, [key]: digits ? e.target.value.replace(/\D/g, '') : e.target.value }));
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const found = validateCouponDraft(d);
    setErrors(found);
    if (Object.keys(found).length === 0) create.mutate();
  };
  return (
    <form className="stack" onSubmit={submit} noValidate>
      <div className="form-grid">
        <TextField label={t('admin.code')} value={d.code} maxLength={40} onChange={(e) => setD({ ...d, code: e.target.value.toUpperCase() })} error={errors.code} />
        <SelectField label={t('admin.kind')} value={d.kind} onChange={(e) => setD({ ...d, kind: e.target.value as CouponKind })}>
          <option value="PERCENT">{t('admin.percent')}</option>
          <option value="FIXED">{t('admin.fixed')}</option>
        </SelectField>
        <TextField label={t('admin.value')} inputMode="numeric" value={d.value} onChange={set('value', true)} error={errors.value} />
        <TextField label={t('admin.minOrder')} inputMode="numeric" value={d.min_order_vnd} onChange={set('min_order_vnd', true)} error={errors.min_order_vnd} />
        <TextField label={t('admin.maxDiscount')} inputMode="numeric" value={d.max_discount_vnd} onChange={set('max_discount_vnd', true)} error={errors.max_discount_vnd} />
        <TextField label={t('admin.usageLimit')} inputMode="numeric" value={d.usage_limit} onChange={set('usage_limit', true)} error={errors.usage_limit} />
        <TextField label={t('admin.startsAt')} type="datetime-local" value={d.starts_at} onChange={set('starts_at')} />
        <TextField label={t('admin.endsAt')} type="datetime-local" value={d.ends_at} onChange={set('ends_at')} error={errors.ends_at} />
      </div>
      {create.error && <InlineError error={create.error} />}
      <div className="row">
        <Button type="submit" loading={create.isPending}>
          {t('admin.createCoupon')}
        </Button>
        <Button variant="secondary" onClick={onDone}>
          {t('common.cancel')}
        </Button>
      </div>
    </form>
  );
}

export function AdminCouponsPage() {
  usePageTitle(t('admin.coupons'));
  const coupons = useQuery({ queryKey: keys.coupons, queryFn: adminApi.coupons });
  const [creating, setCreating] = useState(false);
  return (
    <>
      <div className="toolbar">
        <h1 style={{ marginBottom: 0 }}>{t('admin.coupons')}</h1>
        <Button onClick={() => setCreating(true)}>{t('admin.createCoupon')}</Button>
      </div>
      {coupons.isPending ? (
        <LoadingBlock lines={5} />
      ) : coupons.isError ? (
        <ErrorState error={coupons.error} onRetry={() => coupons.refetch()} />
      ) : coupons.data.length === 0 ? (
        <EmptyState title={t('admin.noCoupons')} />
      ) : (
        <div className="table-wrap card" style={{ padding: 0 }}>
          <table className="table">
            <thead>
              <tr>
                <th scope="col">{t('admin.code')}</th>
                <th scope="col">{t('admin.value')}</th>
                <th scope="col" className="num">
                  {t('admin.minOrder')}
                </th>
                <th scope="col">{t('admin.usage')}</th>
                <th scope="col">{t('admin.startsAt')}</th>
                <th scope="col">{t('admin.endsAt')}</th>
                <th scope="col">{t('orders.status')}</th>
              </tr>
            </thead>
            <tbody>
              {coupons.data.map((c) => (
                <tr key={c.id}>
                  <td>
                    <code>{c.code}</code>
                  </td>
                  <td>
                    {c.kind === 'PERCENT' ? `${c.value}%` : <Price value={c.value} />}
                    {c.max_discount_vnd !== null && (
                      <div className="xs muted">
                        ≤ <Price value={c.max_discount_vnd} />
                      </div>
                    )}
                  </td>
                  <td className="num">
                    <Price value={c.min_order_vnd} />
                  </td>
                  <td>
                    {formatCount(c.used_count)}
                    {c.usage_limit !== null && ` / ${formatCount(c.usage_limit)}`}
                  </td>
                  <td>{c.starts_at ? formatDateTime(c.starts_at) : '—'}</td>
                  <td>{c.ends_at ? formatDateTime(c.ends_at) : '—'}</td>
                  <td>{c.is_active ? <Badge tone="success">{t('admin.active')}</Badge> : <Badge tone="danger">{t('admin.disabled')}</Badge>}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {creating && (
        <Modal title={t('admin.createCoupon')} onClose={() => setCreating(false)}>
          <CouponForm onDone={() => setCreating(false)} />
        </Modal>
      )}
    </>
  );
}

// ------------------------------------------------------------------ categories

export function AdminCategoriesPage() {
  usePageTitle(t('admin.categories'));
  const queryClient = useQueryClient();
  const toast = useToast();
  const categories = useCategories();
  const [name, setName] = useState('');
  const [parent, setParent] = useState('');
  const [error, setError] = useState<string | null>(null);
  const create = useMutation({
    mutationFn: () => adminApi.createCategory({ name: name.trim(), parent_id: parent || null }),
    onSuccess: () => {
      setName('');
      queryClient.invalidateQueries({ queryKey: keys.categories });
      toast('success', t('admin.created'));
    },
  });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const err = validateLength(name, 1, 100) ?? (/[\p{L}\p{N}]/u.test(name) ? null : t('validation.categoryName'));
    setError(err);
    if (!err) create.mutate();
  };
  const tree = categoryTree(categories.data ?? []);
  return (
    <>
      <h1>{t('admin.categories')}</h1>
      <div className="two-col">
        <section className="card">
          {categories.isPending ? (
            <LoadingBlock />
          ) : categories.isError ? (
            <ErrorState error={categories.error} onRetry={() => categories.refetch()} />
          ) : tree.length === 0 ? (
            <EmptyState title={t('search.empty')} />
          ) : (
            <ul>
              {tree.map((root) => (
                <li key={root.id}>
                  <strong>{root.name}</strong> <span className="xs muted">/{root.slug}</span>
                  {root.children.length > 0 && (
                    <ul>
                      {root.children.map((c) => (
                        <li key={c.id}>
                          {c.name} <span className="xs muted">/{c.slug}</span>
                        </li>
                      ))}
                    </ul>
                  )}
                </li>
              ))}
            </ul>
          )}
        </section>
        <form className="card stack" onSubmit={submit} noValidate>
          <h2>{t('admin.createCategory')}</h2>
          <TextField label={t('admin.categoryName')} value={name} maxLength={100} onChange={(e) => setName(e.target.value)} error={error} />
          <SelectField label={t('admin.parentCategory')} value={parent} onChange={(e) => setParent(e.target.value)}>
            <option value="">{t('admin.none')}</option>
            {tree.map((root) => (
              <option key={root.id} value={root.id}>
                {root.name}
              </option>
            ))}
          </SelectField>
          {create.error && <InlineError error={create.error} />}
          <Button type="submit" loading={create.isPending}>
            {t('admin.createCategory')}
          </Button>
        </form>
      </div>
    </>
  );
}
