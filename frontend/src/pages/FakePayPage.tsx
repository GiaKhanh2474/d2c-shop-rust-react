// Local fake gateway screen (PAYMENT_PROVIDER=fake). The backend's /payments/fake/{id}/complete
// signs a webhook exactly as a real gateway would, then redirects back to the order page.

import { useParams, useSearchParams } from 'react-router';

import { API_BASE } from '../api/client';
import { EmptyState, Price } from '../components/ui';
import { t } from '../i18n';
import { NotFoundPage, usePageTitle } from './StatusPages';

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function FakePayPage() {
  usePageTitle(t('fakepay.title'));
  const { paymentId = '' } = useParams();
  const [params] = useSearchParams();
  if (!UUID.test(paymentId)) return <NotFoundPage />;
  const amountRaw = params.get('amount') ?? '';
  const amount = /^\d+$/.test(amountRaw) ? Number(amountRaw) : null;
  const order = params.get('order') ?? '';
  const base = `${API_BASE}/payments/fake/${paymentId}/complete`;
  if (amount === null) return <EmptyState title={t('error.VALIDATION_FAILED')} />;
  return (
    <div className="card fake-pay stack">
      <h1>{t('fakepay.title')}</h1>
      <p className="alert alert--warning">{t('fakepay.notice')}</p>
      <dl className="summary">
        <dt>{t('fakepay.order')}</dt>
        <dd>{order}</dd>
        <dt>{t('fakepay.amount')}</dt>
        <dd>
          <Price value={amount} className="price--lg" />
        </dd>
      </dl>
      <div className="row">
        <a className="btn btn--primary btn--lg" href={`${base}?result=success`}>
          {t('fakepay.success')}
        </a>
        <a className="btn btn--danger btn--lg" href={`${base}?result=fail`}>
          {t('fakepay.fail')}
        </a>
      </div>
    </div>
  );
}
