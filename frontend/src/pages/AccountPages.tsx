import { useState } from 'react';
import { Link } from 'react-router';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { addressApi } from '../api/endpoints';
import type { Address, AddressInput } from '../api/types';
import { useAuth } from '../app/auth';
import { keys } from '../app/queries';
import { AddressForm, formatAddress } from '../components/domain';
import { Badge, Button, ConfirmDialog, EmptyState, ErrorState, InlineError, LoadingBlock, Modal } from '../components/ui';
import { t } from '../i18n';
import { formatDateTime } from '../lib/format';
import { usePageTitle } from './StatusPages';

export function AccountPage() {
  usePageTitle(t('nav.account'));
  const { user } = useAuth();
  if (!user) return null;
  return (
    <div className="card stack">
      <h1>{t('auth.welcome', { name: user.full_name })}</h1>
      <dl className="summary">
        <dt>{t('auth.email')}</dt>
        <dd>{user.email}</dd>
        <dt>{t('admin.role')}</dt>
        <dd>{t(`role.${user.role}`)}</dd>
        <dt>{t('admin.createdAt')}</dt>
        <dd>{formatDateTime(user.created_at)}</dd>
      </dl>
      <div className="row">
        {user.role === 'BUYER' && (
          <>
            <Link to="/account/orders" className="btn btn--primary">
              {t('nav.orders')}
            </Link>
            <Link to="/account/addresses" className="btn btn--secondary">
              {t('nav.addresses')}
            </Link>
          </>
        )}
        {user.role === 'SELLER' && (
          <Link to="/seller" className="btn btn--primary">
            {t('nav.seller')}
          </Link>
        )}
        {user.role === 'ADMIN' && (
          <Link to="/admin" className="btn btn--primary">
            {t('nav.admin')}
          </Link>
        )}
      </div>
    </div>
  );
}

const toInput = ({ id: _id, ...rest }: Address): AddressInput => rest;

export function AddressesPage() {
  usePageTitle(t('address.title'));
  const queryClient = useQueryClient();
  const addresses = useQuery({ queryKey: keys.addresses, queryFn: addressApi.list });
  const [editing, setEditing] = useState<Address | 'new' | null>(null);
  const [deleting, setDeleting] = useState<Address | null>(null);
  const refresh = () => queryClient.invalidateQueries({ queryKey: keys.addresses });
  const save = useMutation({
    mutationFn: (input: AddressInput) => (editing && editing !== 'new' ? addressApi.update(editing.id, input) : addressApi.create(input)),
    onSuccess: () => {
      setEditing(null);
      refresh();
    },
  });
  const remove = useMutation({
    mutationFn: (id: string) => addressApi.remove(id),
    onSuccess: () => {
      setDeleting(null);
      refresh();
    },
  });

  return (
    <>
      <div className="toolbar">
        <h1 style={{ marginBottom: 0 }}>{t('address.title')}</h1>
        <Button
          onClick={() => {
            save.reset();
            setEditing('new');
          }}
        >
          {t('address.add')}
        </Button>
      </div>
      {addresses.isPending ? (
        <LoadingBlock />
      ) : addresses.isError ? (
        <ErrorState error={addresses.error} onRetry={() => addresses.refetch()} />
      ) : addresses.data.length === 0 ? (
        <EmptyState title={t('address.empty')} action={<Button onClick={() => setEditing('new')}>{t('address.add')}</Button>} />
      ) : (
        <div className="stack">
          {addresses.data.map((a) => (
            <article key={a.id} className="card spread">
              <div>
                <strong>{a.recipient_name}</strong> · {a.phone} {a.is_default && <Badge tone="info">{t('address.isDefault')}</Badge>}
                <div className="small muted">{formatAddress(a)}</div>
              </div>
              <div className="row">
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    save.reset();
                    setEditing(a);
                  }}
                >
                  {t('common.edit')}
                </Button>
                <Button variant="ghost" size="sm" onClick={() => setDeleting(a)}>
                  {t('common.delete')}
                </Button>
              </div>
            </article>
          ))}
          <InlineError error={remove.error} />
        </div>
      )}
      {editing && (
        <Modal title={editing === 'new' ? t('address.add') : t('address.edit')} onClose={() => setEditing(null)}>
          <AddressForm initial={editing === 'new' ? undefined : toInput(editing)} submitting={save.isPending} onSubmit={(v) => save.mutate(v)} onCancel={() => setEditing(null)} />
          <InlineError error={save.error} />
        </Modal>
      )}
      {deleting && (
        <ConfirmDialog
          title={t('common.delete')}
          body={t('address.deleteConfirm', { name: deleting.recipient_name })}
          confirmLabel={t('common.delete')}
          danger
          loading={remove.isPending}
          onConfirm={() => remove.mutate(deleting.id)}
          onCancel={() => setDeleting(null)}
        />
      )}
    </>
  );
}
