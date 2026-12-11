import { useState, type FormEvent } from 'react';
import { Link, Navigate, useNavigate, useSearchParams } from 'react-router';

import type { User } from '../api/types';
import { useAuth } from '../app/auth';
import { safeNext } from '../app/guards';
import { Button, InlineError, TextField } from '../components/ui';
import { t } from '../i18n';
import { isApiError } from '../lib/errors';
import { collectErrors, validateEmail, validateLength, validatePassword } from '../lib/validation';
import { usePageTitle } from './StatusPages';

function homeFor(user: User, next: string): string {
  if (next !== '/') return next;
  if (user.role === 'ADMIN') return '/admin';
  if (user.role === 'SELLER') return '/seller';
  return '/';
}

export function LoginPage() {
  usePageTitle(t('auth.loginTitle'));
  const { login, user } = useAuth();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const next = safeNext(params.get('next'));
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [errors, setErrors] = useState<{ email?: string; password?: string }>({});
  const [submitting, setSubmitting] = useState(false);
  const [failure, setFailure] = useState<unknown>(null);

  if (user && !submitting) return <Navigate to={homeFor(user, next)} replace />;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const found = collectErrors({ email: validateEmail(email), password: password ? null : t('validation.password') });
    setErrors(found);
    if (Object.keys(found).length > 0) return;
    setSubmitting(true);
    setFailure(null);
    try {
      const signedIn = await login(email, password);
      navigate(homeFor(signedIn, next), { replace: true });
    } catch (err) {
      setFailure(err);
      setSubmitting(false);
    }
  };

  return (
    <div className="card auth-card">
      <h1>{t('auth.loginTitle')}</h1>
      <form className="stack" onSubmit={submit} noValidate>
        <TextField label={t('auth.email')} type="email" autoComplete="email" value={email} onChange={(e) => setEmail(e.target.value)} error={errors.email} required />
        <TextField label={t('auth.password')} type="password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} error={errors.password} required />
        {failure !== null &&
          (isApiError(failure, 'UNAUTHORIZED') ? (
            <p className="alert alert--danger" role="alert">
              {t('error.loginFailed')}
            </p>
          ) : (
            <InlineError error={failure} />
          ))}
        <Button type="submit" block size="lg" loading={submitting}>
          {t('auth.loginTitle')}
        </Button>
      </form>
      <p className="small">
        {t('auth.noAccount')} <Link to={`/register${next !== '/' ? `?next=${encodeURIComponent(next)}` : ''}`}>{t('nav.register')}</Link>
      </p>
    </div>
  );
}

export function RegisterPage() {
  usePageTitle(t('auth.registerTitle'));
  const { register, user } = useAuth();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const next = safeNext(params.get('next'));
  const [form, setForm] = useState({ full_name: '', email: '', password: '' });
  const [errors, setErrors] = useState<Partial<Record<keyof typeof form, string>>>({});
  const [submitting, setSubmitting] = useState(false);
  const [failure, setFailure] = useState<unknown>(null);

  if (user && !submitting) return <Navigate to={homeFor(user, next)} replace />;

  const set = (key: keyof typeof form) => (e: { target: { value: string } }) => setForm((f) => ({ ...f, [key]: e.target.value }));
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const found = collectErrors({
      full_name: validateLength(form.full_name, 1, 100),
      email: validateEmail(form.email),
      password: validatePassword(form.password),
    });
    setErrors(found);
    if (Object.keys(found).length > 0) return;
    setSubmitting(true);
    setFailure(null);
    try {
      const created = await register(form.email, form.password, form.full_name);
      navigate(homeFor(created, next), { replace: true });
    } catch (err) {
      setFailure(err);
      setSubmitting(false);
    }
  };

  return (
    <div className="card auth-card">
      <h1>{t('auth.registerTitle')}</h1>
      <form className="stack" onSubmit={submit} noValidate>
        <TextField label={t('auth.fullName')} autoComplete="name" value={form.full_name} maxLength={100} onChange={set('full_name')} error={errors.full_name} required />
        <TextField label={t('auth.email')} type="email" autoComplete="email" value={form.email} onChange={set('email')} error={errors.email} required />
        <TextField
          label={t('auth.password')}
          type="password"
          autoComplete="new-password"
          value={form.password}
          onChange={set('password')}
          error={errors.password}
          hint={t('auth.passwordHint')}
          maxLength={128}
          required
        />
        {failure !== null &&
          (isApiError(failure, 'CONFLICT') ? (
            <p className="alert alert--danger" role="alert">
              {t('error.emailTaken')}
            </p>
          ) : (
            <InlineError error={failure} />
          ))}
        <Button type="submit" block size="lg" loading={submitting}>
          {t('nav.register')}
        </Button>
      </form>
      <p className="small">
        {t('auth.haveAccount')} <Link to="/login">{t('nav.login')}</Link>
      </p>
    </div>
  );
}
