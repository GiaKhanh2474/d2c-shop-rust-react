import { useState, type FormEvent } from 'react';
import { Link, useParams, useSearchParams } from 'react-router';
import { keepPreviousData, useQuery } from '@tanstack/react-query';

import { catalogApi } from '../api/endpoints';
import type { ProductQuery, ProductSort } from '../api/types';
import { keys, useCategories } from '../app/queries';
import { ProductCard, ProductGridSkeleton } from '../components/domain';
import { Button, Chip, EmptyState, ErrorState, Pagination, SelectField, TextField } from '../components/ui';
import { t } from '../i18n';
import { formatCount } from '../lib/format';
import { LIMITS, validateIntRange } from '../lib/validation';
import { NotFoundPage, usePageTitle } from './StatusPages';

const PAGE_SIZE = 20;
const SORTS: ProductSort[] = ['newest', 'best_selling', 'price_asc', 'price_desc', 'rating'];
const SIZES = ['S', 'M', 'L', 'XL', '39', '40', '41', '42'];
const COLORS = ['Đen', 'Trắng', 'Be', 'Xám', 'Xanh navy', 'Nâu'];

function ProductRail({ title, sort, to }: { title: string; sort: ProductSort; to: string }) {
  const query = useQuery({ queryKey: keys.products({ sort, page_size: 10 }), queryFn: () => catalogApi.products({ sort, page_size: 10 }) });
  return (
    <section className="section" aria-labelledby={`rail-${sort}`}>
      <div className="spread">
        <h2 id={`rail-${sort}`}>{title}</h2>
        <Link to={to}>{t('home.viewAll')}</Link>
      </div>
      {query.isPending ? (
        <ProductGridSkeleton count={10} />
      ) : query.isError ? (
        <ErrorState error={query.error} onRetry={() => query.refetch()} />
      ) : query.data.items.length === 0 ? (
        <EmptyState title={t('search.empty')} />
      ) : (
        <div className="grid">
          {query.data.items.map((p) => (
            <ProductCard key={p.id} product={p} />
          ))}
        </div>
      )}
    </section>
  );
}

export function HomePage() {
  usePageTitle(t('brand.tagline'));
  return (
    <>
      <div className="hero">
        <h1>{t('home.hero')}</h1>
        <p>{t('home.heroSub')}</p>
      </div>
      <ProductRail title={t('home.bestSelling')} sort="best_selling" to="/search?sort=best_selling" />
      <ProductRail title={t('home.newest')} sort="newest" to="/search?sort=newest" />
    </>
  );
}

function readQuery(params: URLSearchParams, category?: string): ProductQuery {
  const int = (key: string) => {
    const v = params.get(key);
    return v && /^\d+$/.test(v) ? Number(v) : undefined;
  };
  const sort = params.get('sort') as ProductSort | null;
  return {
    q: params.get('q')?.slice(0, 100) || undefined,
    category,
    min_price: int('min_price'),
    max_price: int('max_price'),
    min_rating: int('min_rating'),
    size: params.get('size') || undefined,
    color: params.get('color') || undefined,
    sort: sort && SORTS.includes(sort) ? sort : undefined,
    page: int('page') ?? 1,
    page_size: PAGE_SIZE,
  };
}

function PriceFilter({ min, max, onApply }: { min?: number; max?: number; onApply: (min?: number, max?: number) => void }) {
  const [lo, setLo] = useState(min === undefined ? '' : String(min));
  const [hi, setHi] = useState(max === undefined ? '' : String(max));
  const [error, setError] = useState<string | null>(null);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const err = (lo && validateIntRange(lo, 0, LIMITS.maxPriceVnd)) || (hi && validateIntRange(hi, 0, LIMITS.maxPriceVnd)) || null;
    if (err) return setError(err);
    if (lo && hi && Number(lo) > Number(hi)) return setError(t('validation.priceRange'));
    setError(null);
    onApply(lo ? Number(lo) : undefined, hi ? Number(hi) : undefined);
  };
  return (
    <form onSubmit={submit} noValidate>
      <fieldset>
        <legend>{t('search.price')}</legend>
        <div className="row" style={{ flexWrap: 'nowrap' }}>
          <TextField label={t('search.minPrice')} inputMode="numeric" value={lo} onChange={(e) => setLo(e.target.value.replace(/\D/g, ''))} />
          <TextField label={t('search.maxPrice')} inputMode="numeric" value={hi} onChange={(e) => setHi(e.target.value.replace(/\D/g, ''))} />
        </div>
        {error && (
          <p className="field__error" role="alert">
            {error}
          </p>
        )}
        <Button type="submit" variant="secondary" size="sm" block>
          {t('search.apply')}
        </Button>
      </fieldset>
    </form>
  );
}

export function CatalogPage() {
  const { slug } = useParams();
  const [params, setParams] = useSearchParams();
  const [filtersOpen, setFiltersOpen] = useState(false);
  const categories = useCategories();
  const query = readQuery(params, slug);
  const category = slug ? categories.data?.find((c) => c.slug === slug) : undefined;
  const title = category ? category.name : query.q ? t('search.title', { q: query.q }) : t('search.allProducts');
  usePageTitle(title);

  const products = useQuery({
    queryKey: keys.products(query),
    queryFn: () => catalogApi.products(query),
    placeholderData: keepPreviousData,
  });

  if (slug && categories.isSuccess && !category) return <NotFoundPage />;

  const update = (changes: Record<string, string | number | undefined>) => {
    const next = new URLSearchParams(params);
    for (const [key, value] of Object.entries(changes)) {
      if (value === undefined || value === '') next.delete(key);
      else next.set(key, String(value));
    }
    if (!('page' in changes)) next.delete('page');
    setParams(next);
  };
  const toggle = (key: 'size' | 'color' | 'min_rating', value: string) => update({ [key]: params.get(key) === value ? undefined : value });
  const children = category ? (categories.data ?? []).filter((c) => c.parent_id === category.id) : [];
  const hasFilters = ['min_price', 'max_price', 'min_rating', 'size', 'color'].some((k) => params.has(k));

  return (
    <div className="catalog">
      <aside className="filters" data-open={filtersOpen} aria-label={t('search.filters')}>
        <div className="spread">
          <h2>{t('search.filters')}</h2>
          <Button variant="ghost" size="sm" className="filters__toggle" onClick={() => setFiltersOpen(false)}>
            {t('common.close')}
          </Button>
        </div>
        {children.length > 0 && (
          <fieldset>
            <legend>{t('nav.categories')}</legend>
            <ul className="stack" style={{ listStyle: 'none', padding: 0, margin: 0 }}>
              {children.map((c) => (
                <li key={c.id}>
                  <Link to={`/c/${c.slug}`}>{c.name}</Link>
                </li>
              ))}
            </ul>
          </fieldset>
        )}
        <PriceFilter key={`${query.min_price}-${query.max_price}`} min={query.min_price} max={query.max_price} onApply={(min, max) => update({ min_price: min, max_price: max })} />
        <fieldset>
          <legend>{t('search.rating')}</legend>
          <div className="row">
            {[4, 3].map((n) => (
              <Chip key={n} selected={query.min_rating === n} onClick={() => toggle('min_rating', String(n))}>
                {t('search.ratingAtLeast', { n })}
              </Chip>
            ))}
          </div>
        </fieldset>
        <fieldset>
          <legend>{t('search.size')}</legend>
          <div className="row">
            {SIZES.map((s) => (
              <Chip key={s} selected={query.size === s} onClick={() => toggle('size', s)}>
                {s}
              </Chip>
            ))}
          </div>
        </fieldset>
        <fieldset>
          <legend>{t('search.color')}</legend>
          <div className="row">
            {COLORS.map((c) => (
              <Chip key={c} selected={query.color === c} onClick={() => toggle('color', c)}>
                {c}
              </Chip>
            ))}
          </div>
        </fieldset>
        {hasFilters && (
          <Button variant="ghost" block onClick={() => update({ min_price: undefined, max_price: undefined, min_rating: undefined, size: undefined, color: undefined })}>
            {t('search.clearFilters')}
          </Button>
        )}
      </aside>
      <section aria-labelledby="catalog-title">
        <div className="toolbar">
          <div>
            <h1 id="catalog-title" style={{ marginBottom: 0 }}>
              {title}
            </h1>
            {products.data && <span className="small muted">{t('search.count', { n: formatCount(products.data.total) })}</span>}
          </div>
          <div className="row">
            <Button variant="secondary" className="filters__toggle" onClick={() => setFiltersOpen(true)}>
              {t('search.filters')}
            </Button>
            <SelectField label={t('search.sort')} value={query.sort ?? (query.q ? '' : 'newest')} onChange={(e) => update({ sort: e.target.value || undefined })}>
              {query.q && <option value="">{t('search.sort')}</option>}
              {SORTS.map((s) => (
                <option key={s} value={s}>
                  {t(`sort.${s}`)}
                </option>
              ))}
            </SelectField>
          </div>
        </div>
        {products.isPending ? (
          <ProductGridSkeleton count={12} />
        ) : products.isError ? (
          <ErrorState error={products.error} onRetry={() => products.refetch()} />
        ) : products.data.items.length === 0 ? (
          <EmptyState
            title={t('search.empty')}
            description={t('search.emptyHint')}
            action={
              hasFilters ? (
                <Button variant="secondary" onClick={() => setParams(query.q ? { q: query.q } : {})}>
                  {t('search.clearFilters')}
                </Button>
              ) : undefined
            }
          />
        ) : (
          <>
            <div className="grid" aria-busy={products.isFetching}>
              {products.data.items.map((p) => (
                <ProductCard key={p.id} product={p} />
              ))}
            </div>
            <Pagination page={products.data.page} pageSize={products.data.page_size} total={products.data.total} onPage={(page) => update({ page })} />
          </>
        )}
      </section>
    </div>
  );
}
