// Route guards. They improve UX only; the server enforces RBAC on every endpoint.

import type { ReactNode } from 'react';
import { Navigate, useLocation } from 'react-router';

import type { Role } from '../api/types';
import { LoadingBlock } from '../components/ui';
import { ForbiddenPage } from '../pages/StatusPages';
import { useAuth } from './auth';

export function RequireAuth({ roles, children }: { roles?: Role[]; children: ReactNode }) {
  const { user, ready } = useAuth();
  const location = useLocation();
  if (!ready) return <LoadingBlock />;
  if (!user) {
    const next = encodeURIComponent(`${location.pathname}${location.search}`);
    return <Navigate to={`/login?next=${next}`} replace />;
  }
  if (roles && !roles.includes(user.role)) return <ForbiddenPage />;
  return <>{children}</>;
}

/** Only allows same-origin relative paths as a post-login redirect target (no open redirect). */
export function safeNext(raw: string | null): string {
  if (!raw || !raw.startsWith('/') || raw.startsWith('//') || raw.startsWith('/\\')) return '/';
  return raw;
}
