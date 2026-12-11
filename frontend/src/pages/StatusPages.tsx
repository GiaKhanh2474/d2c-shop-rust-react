import { useEffect } from 'react';

import { BackHome, EmptyState } from '../components/ui';
import { t } from '../i18n';

export function usePageTitle(title: string) {
  useEffect(() => {
    document.title = `${title} | ${t('brand.name')}`;
  }, [title]);
}

export function NotFoundPage() {
  usePageTitle(t('page.notFound'));
  return <EmptyState title={t('page.notFound')} description={t('page.notFoundHint')} action={<BackHome />} />;
}

export function ForbiddenPage() {
  usePageTitle(t('page.forbidden'));
  return <EmptyState title={t('page.forbidden')} description={t('page.forbiddenHint')} action={<BackHome />} />;
}
