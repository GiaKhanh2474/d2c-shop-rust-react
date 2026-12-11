import { useMemo, useState, type FormEvent } from 'react';
import { Link, useLocation, useNavigate, useParams } from 'react-router';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { cartApi, catalogApi } from '../api/endpoints';
import type { ProductDetail, Variant } from '../api/types';
import { useAuth } from '../app/auth';
import { keys } from '../app/queries';
import { PLACEHOLDER_IMAGE } from '../components/domain';
import { Badge, Button, Chip, EmptyState, ErrorState, InlineError, LoadingBlock, Pagination, Price, QuantityStepper, RatingStars, TextArea, useToast } from '../components/ui';
import { t } from '../i18n';
import { isApiError } from '../lib/errors';
import { formatCount, formatDateTime, formatRating } from '../lib/format';
import { LIMITS, validateLength } from '../lib/validation';
import { NotFoundPage, usePageTitle } from './StatusPages';

const unique = (values: (string | null)[]) => [...new Set(values.filter((v): v is string => Boolean(v)))];

function Gallery({ product }: { product: ProductDetail }) {
  const images = product.images.length > 0 ? product.images : [{ url: product.thumbnail_url ?? PLACEHOLDER_IMAGE, alt: product.name, position: 0 }];
  const [active, setActive] = useState(0);
  const current = images[Math.min(active, images.length - 1)] ?? images[0];
  return (
    <div className="pdp__gallery">
      {current && <img src={current.url} alt={current.alt || product.name} width={800} height={600} />}
      {images.length > 1 && (
        <div className="pdp__thumbs">
          {images.map((img, i) => (
            <button key={img.url + i} type="button" aria-pressed={i === active} aria-label={img.alt || `${product.name} ${i + 1}`} onClick={() => setActive(i)}>
              <img src={img.url} alt="" width={72} height={54} loading="lazy" />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function BuyBox({ product }: { product: ProductDetail }) {
  const { user } = useAuth();
  const navigate = useNavigate();
  const location = useLocation();
  const queryClient = useQueryClient();
  const toast = useToast();
  const sizes = unique(product.variants.map((v) => v.size));
  const colors = unique(product.variants.map((v) => v.color));
  const [size, setSize] = useState<string | null>(sizes.length === 1 ? (sizes[0] ?? null) : null);
  const [color, setColor] = useState<string | null>(colors.length === 1 ? (colors[0] ?? null) : null);
  const [quantity, setQuantity] = useState(1);
  const [hint, setHint] = useState<string | null>(null);

  const variant: Variant | undefined = product.variants.find((v) => (sizes.length === 0 || v.size === size) && (colors.length === 0 || v.color === color));
  const available = (s: string | null, c: string | null) => product.variants.some((v) => (s === null || v.size === s) && (c === null || v.color === c) && v.stock > 0);
  const price = variant?.price_vnd;

  const add = useMutation({
    mutationFn: (v: Variant) => cartApi.add(v.id, quantity),
    onSuccess: (cart) => {
      queryClient.setQueryData(keys.cart, cart);
      toast('success', t('product.added'));
    },
  });

  const submit = () => {
    if (!user) {
      navigate(`/login?next=${encodeURIComponent(location.pathname)}`);
      return;
    }
    if (!variant) {
      setHint(t('product.chooseVariant'));
      return;
    }
    setHint(null);
    add.mutate(variant);
  };

  const maxQty = Math.min(variant?.stock ?? LIMITS.maxQuantity, LIMITS.maxQuantity);
  const outOfStock = !product.in_stock || (variant !== undefined && variant.stock === 0);
  const canBuy = !user || user.role === 'BUYER';

  return (
    <div className="stack">
      <h1>{product.name}</h1>
      <div className="row small">
        {product.rating_count > 0 ? (
          <>
            <span>{formatRating(product.rating_avg)}</span>
            <RatingStars value={product.rating_avg} count={product.rating_count} />
            <span className="muted">({formatCount(product.rating_count)})</span>
          </>
        ) : (
          <span className="muted">{t('product.noReviews')}</span>
        )}
        <span className="muted">· {t('product.sold', { n: formatCount(product.sold_count) })}</span>
      </div>
      <div className="price-box">
        {price !== undefined ? (
          <Price value={price} className="price--lg" />
        ) : product.min_price_vnd === product.max_price_vnd ? (
          <Price value={product.min_price_vnd} className="price--lg" />
        ) : (
          <span className="price price--lg">
            <Price value={product.min_price_vnd} /> – <Price value={product.max_price_vnd} />
          </span>
        )}
      </div>
      {sizes.length > 0 && (
        <div className="option-group" role="group" aria-label={t('search.size')}>
          <span className="muted">{t('search.size')}</span>
          <div className="row">
            {sizes.map((s) => (
              <Chip key={s} selected={size === s} disabled={!available(s, color)} onClick={() => setSize(size === s ? null : s)}>
                {s}
              </Chip>
            ))}
          </div>
        </div>
      )}
      {colors.length > 0 && (
        <div className="option-group" role="group" aria-label={t('search.color')}>
          <span className="muted">{t('search.color')}</span>
          <div className="row">
            {colors.map((c) => (
              <Chip key={c} selected={color === c} disabled={!available(size, c)} onClick={() => setColor(color === c ? null : c)}>
                {c}
              </Chip>
            ))}
          </div>
        </div>
      )}
      <div className="option-group">
        <span className="muted">{t('product.quantity')}</span>
        <div className="row">
          <QuantityStepper value={Math.min(quantity, Math.max(1, maxQty))} max={Math.max(1, maxQty)} onChange={setQuantity} disabled={outOfStock} />
          {variant && (
            <span className="small muted" aria-live="polite">
              {variant.stock === 0 ? t('product.outOfStock') : variant.stock <= 5 ? t('product.lowStock', { n: variant.stock }) : t('product.inStock', { n: formatCount(variant.stock) })}
            </span>
          )}
        </div>
      </div>
      {hint && (
        <p className="field__error" role="alert">
          {hint}
        </p>
      )}
      <InlineError error={add.error} />
      {outOfStock ? (
        <Badge tone="warning">{t('product.outOfStock')}</Badge>
      ) : canBuy ? (
        <div className="sticky-buy-wrap">
          <Button size="lg" loading={add.isPending} onClick={submit}>
            {user ? t('product.addToCart') : t('product.loginToBuy')}
          </Button>
        </div>
      ) : (
        <p className="muted small">{t('product.buyerOnly')}</p>
      )}
      {canBuy && !outOfStock && (
        <div className="sticky-buy" aria-hidden="true">
          {price !== undefined ? <Price value={price} /> : <Price value={product.min_price_vnd} />}
          <Button tabIndex={-1} loading={add.isPending} onClick={submit}>
            {user ? t('product.addToCart') : t('product.loginToBuy')}
          </Button>
        </div>
      )}
    </div>
  );
}

function ReviewForm({ productId }: { productId: string }) {
  const queryClient = useQueryClient();
  const toast = useToast();
  const [rating, setRating] = useState(0);
  const [content, setContent] = useState('');
  const [error, setError] = useState<string | null>(null);
  const create = useMutation({
    mutationFn: () => catalogApi.createReview(productId, { rating, content: content.trim() || undefined }),
    onSuccess: () => {
      setRating(0);
      setContent('');
      toast('success', t('product.reviewThanks'));
      queryClient.invalidateQueries({ queryKey: ['reviews', productId] });
      queryClient.invalidateQueries({ queryKey: ['product'] });
    },
  });
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const found = rating < 1 || rating > 5 ? t('validation.rating') : validateLength(content, 0, 2000);
    setError(found);
    if (!found) create.mutate();
  };
  return (
    <form className="card stack" onSubmit={submit} noValidate>
      <h3>{t('product.writeReview')}</h3>
      <div role="radiogroup" aria-label={t('product.yourRating')} className="row">
        {[1, 2, 3, 4, 5].map((n) => (
          <Chip key={n} selected={rating === n} role="radio" aria-checked={rating === n} onClick={() => setRating(n)}>
            {n} ★
          </Chip>
        ))}
      </div>
      <TextArea label={t('product.reviewContent')} value={content} maxLength={2000} onChange={(e) => setContent(e.target.value)} />
      {error && (
        <p className="field__error" role="alert">
          {error}
        </p>
      )}
      {create.error && (isApiError(create.error, 'REVIEW_NOT_ALLOWED') || isApiError(create.error, 'CONFLICT')) ? (
        <p className="alert alert--warning" role="alert">
          {t('error.REVIEW_NOT_ALLOWED')}
        </p>
      ) : (
        <InlineError error={create.error} />
      )}
      <div>
        <Button type="submit" loading={create.isPending}>
          {t('product.submitReview')}
        </Button>
      </div>
    </form>
  );
}

function Reviews({ product }: { product: ProductDetail }) {
  const { user } = useAuth();
  const [page, setPage] = useState(1);
  const reviews = useQuery({ queryKey: keys.reviews(product.id, page), queryFn: () => catalogApi.reviews(product.id, page) });
  return (
    <section className="card section" aria-labelledby="reviews-title">
      <h2 id="reviews-title">{t('product.reviews')}</h2>
      {user?.role === 'BUYER' && <ReviewForm productId={product.id} />}
      {reviews.isPending ? (
        <LoadingBlock lines={3} />
      ) : reviews.isError ? (
        <ErrorState error={reviews.error} onRetry={() => reviews.refetch()} />
      ) : reviews.data.items.length === 0 ? (
        <p className="muted">{t('product.noReviews')}</p>
      ) : (
        <>
          {reviews.data.items.map((r) => (
            <article key={r.id} className="review">
              <div className="row small">
                <strong>{r.user_name}</strong>
                <RatingStars value={r.rating} count={1} />
                <span className="muted">{formatDateTime(r.created_at)}</span>
              </div>
              {r.content && <p className="description">{r.content}</p>}
            </article>
          ))}
          <Pagination page={reviews.data.page} pageSize={reviews.data.page_size} total={reviews.data.total} onPage={setPage} />
        </>
      )}
    </section>
  );
}

export function ProductPage() {
  const { slug = '' } = useParams();
  const product = useQuery({ queryKey: keys.product(slug), queryFn: () => catalogApi.product(slug) });
  const title = useMemo(() => product.data?.name ?? t('common.loading'), [product.data]);
  usePageTitle(title);

  if (product.isPending) return <LoadingBlock lines={8} />;
  if (product.isError) {
    if (isApiError(product.error, 'NOT_FOUND')) return <NotFoundPage />;
    return <ErrorState error={product.error} onRetry={() => product.refetch()} />;
  }
  const p = product.data;
  if (p.variants.length === 0) return <EmptyState title={t('product.unavailable')} />;
  return (
    <>
      <nav aria-label="breadcrumb" className="small" style={{ marginBottom: 16 }}>
        <Link to="/">{t('brand.name')}</Link> › <Link to={`/c/${p.category.slug}`}>{p.category.name}</Link>
      </nav>
      <div className="card pdp section">
        <Gallery product={p} />
        <BuyBox product={p} />
      </div>
      <section className="card section" aria-labelledby="desc-title">
        <h2 id="desc-title">{t('product.description')}</h2>
        <p className="description">{p.description}</p>
      </section>
      <Reviews product={p} />
    </>
  );
}
