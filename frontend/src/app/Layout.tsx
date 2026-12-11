import { useEffect, useState, type FormEvent } from 'react';
import { Link, NavLink, Outlet, useLocation, useNavigate, useSearchParams } from 'react-router';

import { t } from '../i18n';
import { Button } from '../components/ui';
import { useAuth } from './auth';
import { categoryTree, useCart, useCategories } from './queries';

function SearchBox() {
  const [params] = useSearchParams();
  const location = useLocation();
  const navigate = useNavigate();
  const [q, setQ] = useState(params.get('q') ?? '');
  useEffect(() => {
    if (location.pathname === '/search') setQ(params.get('q') ?? '');
  }, [location.pathname, params]);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const text = q.trim().slice(0, 100);
    navigate(text ? `/search?q=${encodeURIComponent(text)}` : '/search');
  };
  return (
    <form className="search" role="search" onSubmit={submit}>
      <label htmlFor="global-search" className="sr-only">
        {t('nav.search')}
      </label>
      <input id="global-search" type="search" value={q} maxLength={100} placeholder={t('nav.searchPlaceholder')} onChange={(e) => setQ(e.target.value)} />
      <Button type="submit">{t('nav.search')}</Button>
    </form>
  );
}

function CartLink() {
  const cart = useCart();
  const count = cart.data?.items.reduce((sum, item) => sum + item.quantity, 0) ?? 0;
  return (
    <Link to="/cart" className="cart-link" aria-label={`${t('nav.cart')} (${count})`}>
      <svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="2">
        <circle cx="9" cy="21" r="1" />
        <circle cx="20" cy="21" r="1" />
        <path d="M1 1h4l2.7 13.4a2 2 0 0 0 2 1.6h9.7a2 2 0 0 0 2-1.6L23 6H6" />
      </svg>
      {t('nav.cart')}
      <span className="cart-count">{count}</span>
    </Link>
  );
}

function Header() {
  const { user, logout } = useAuth();
  const navigate = useNavigate();
  const categories = useCategories();
  const roots = categoryTree(categories.data ?? []);
  return (
    <header>
      <div className="header">
        <div className="header__bar">
          <Link to="/" className="logo" aria-label={t('brand.name')}>
            <img src="/favicon.svg" alt="" width={32} height={32} />
            {t('brand.name')}
          </Link>
          <SearchBox />
          <nav className="header__actions" aria-label={t('nav.account')}>
            {user?.role === 'SELLER' && <Link to="/seller">{t('nav.seller')}</Link>}
            {user?.role === 'ADMIN' && <Link to="/admin">{t('nav.admin')}</Link>}
            {user?.role === 'BUYER' && (
              <>
                <Link to="/account/orders">{t('nav.orders')}</Link>
                <CartLink />
              </>
            )}
            {user ? (
              <>
                <Link to="/account">{user.full_name}</Link>
                <button
                  type="button"
                  className="linklike"
                  style={{ color: 'inherit' }}
                  onClick={async () => {
                    await logout();
                    navigate('/');
                  }}
                >
                  {t('nav.logout')}
                </button>
              </>
            ) : (
              <>
                <Link to="/login">{t('nav.login')}</Link>
                <Link to="/register">{t('nav.register')}</Link>
              </>
            )}
          </nav>
        </div>
      </div>
      {roots.length > 0 && (
        <nav className="catnav" aria-label={t('nav.categories')}>
          <ul>
            {roots.map((c) => (
              <li key={c.id}>
                <NavLink to={`/c/${c.slug}`}>{c.name}</NavLink>
              </li>
            ))}
          </ul>
        </nav>
      )}
    </header>
  );
}

export function Layout() {
  const location = useLocation();
  useEffect(() => {
    window.scrollTo?.(0, 0);
  }, [location.pathname]);
  return (
    <>
      <a href="#main" className="skip-link">
        {t('nav.skip')}
      </a>
      <Header />
      <main id="main" tabIndex={-1}>
        <div className="container">
          <Outlet />
        </div>
      </main>
      <footer className="footer">
        <div className="container spread">
          <span>
            © {new Date().getFullYear()} {t('brand.name')} — {t('brand.tagline')}
          </span>
          <span>{t('footer.note')}</span>
        </div>
      </footer>
    </>
  );
}

export function SideLayout({ title, links }: { title: string; links: { to: string; label: string; end?: boolean }[] }) {
  return (
    <div className="side-layout">
      <nav className="side-nav" aria-label={title}>
        <h2 className="small muted">{title}</h2>
        <ul>
          {links.map((l) => (
            <li key={l.to}>
              <NavLink to={l.to} end={l.end}>
                {l.label}
              </NavLink>
            </li>
          ))}
        </ul>
      </nav>
      <div>
        <Outlet />
      </div>
    </div>
  );
}
