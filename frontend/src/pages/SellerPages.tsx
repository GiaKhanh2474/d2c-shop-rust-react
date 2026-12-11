// Seller channel. Admins reuse these screens (/admin/products) and see every seller's products.

import { useState, type FormEvent } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { sellerApi } from '../api/endpoints';
import type { ProductDetail, ProductInput, ProductStatus } from '../api/types';
import { keys, useCategories } from '../app/queries';
import { PLACEHOLDER_IMAGE } from '../components/domain';
import { Badge, Button, EmptyState, ErrorState, InlineError, LoadingBlock, Pagination, Price, SelectField, TextArea, TextField, useToast } from '../components/ui';
import { t } from '../i18n';
import { fieldOf, isApiError } from '../lib/errors';
import { LIMITS, validateImageUrl, validateIntRange, validateLength } from '../lib/validation';
import { NotFoundPage, usePageTitle } from './StatusPages';

const STATUSES: ProductStatus[] = ['DRAFT', 'ACTIVE', 'ARCHIVED'];
const STATUS_TONE = { DRAFT: 'neutral', ACTIVE: 'success', ARCHIVED: 'warning' } as const;

export function SellerProductsPage({ basePath = '/seller/products', title = t('seller.products') }: { basePath?: string; title?: string }) {
  usePageTitle(title);
  const [params, setParams] = useSearchParams();
  const [q, setQ] = useState(params.get('q') ?? '');
  const status = STATUSES.find((s) => s === params.get('status'));
  const page = Number(params.get('page') ?? '1') || 1;
  const query = { q: params.get('q') || undefined, status, page };
  const products = useQuery({ queryKey: keys.sellerProducts(query), queryFn: () => sellerApi.products(query), placeholderData: keepPreviousData });
  const update = (changes: Record<string, string | undefined>) => {
    const next = new URLSearchParams(params);
    for (const [k, v] of Object.entries(changes)) {
      if (v) next.set(k, v);
      else next.delete(k);
    }
    setParams(next);
  };
  return (
    <>
      <div className="toolbar">
        <h1 style={{ marginBottom: 0 }}>{title}</h1>
        <Link to={`${basePath}/new`} className="btn btn--primary">
          {t('seller.newProduct')}
        </Link>
      </div>
      <form
        className="row"
        style={{ marginBottom: 16, alignItems: 'flex-end' }}
        onSubmit={(e) => {
          e.preventDefault();
          update({ q: q.trim().slice(0, 100) || undefined, page: undefined });
        }}
      >
        <TextField label={t('nav.search')} value={q} maxLength={100} onChange={(e) => setQ(e.target.value)} type="search" />
        <SelectField label={t('seller.status')} value={status ?? ''} onChange={(e) => update({ status: e.target.value || undefined, page: undefined })}>
          <option value="">{t('common.all')}</option>
          {STATUSES.map((s) => (
            <option key={s} value={s}>
              {t(`productStatus.${s}`)}
            </option>
          ))}
        </SelectField>
        <Button type="submit" variant="secondary">
          {t('nav.search')}
        </Button>
      </form>
      {products.isPending ? (
        <LoadingBlock lines={6} />
      ) : products.isError ? (
        <ErrorState error={products.error} onRetry={() => products.refetch()} />
      ) : products.data.items.length === 0 ? (
        <EmptyState
          title={t('seller.noProducts')}
          action={
            <Link to={`${basePath}/new`} className="btn btn--primary">
              {t('seller.newProduct')}
            </Link>
          }
        />
      ) : (
        <>
          <div className="table-wrap card" style={{ padding: 0 }}>
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">{t('seller.name')}</th>
                  <th scope="col">{t('seller.category')}</th>
                  <th scope="col" className="num">
                    {t('seller.priceRange')}
                  </th>
                  <th scope="col" className="num">
                    {t('seller.stock')}
                  </th>
                  <th scope="col">{t('seller.status')}</th>
                  <th scope="col">
                    <span className="sr-only">{t('common.actions')}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {products.data.items.map((p) => (
                  <tr key={p.id}>
                    <td>
                      <div className="row" style={{ flexWrap: 'nowrap' }}>
                        <img src={p.thumbnail_url ?? PLACEHOLDER_IMAGE} alt="" width={48} height={36} style={{ objectFit: 'cover', borderRadius: 4 }} />
                        {p.name}
                      </div>
                    </td>
                    <td>{p.category.name}</td>
                    <td className="num">
                      <Price value={p.min_price_vnd} />
                      {p.max_price_vnd !== p.min_price_vnd && (
                        <>
                          {' – '}
                          <Price value={p.max_price_vnd} />
                        </>
                      )}
                    </td>
                    <td className="num">{p.variants.reduce((sum, v) => sum + v.stock, 0)}</td>
                    <td>
                      <Badge tone={STATUS_TONE[p.status]}>{t(`productStatus.${p.status}`)}</Badge>
                    </td>
                    <td>
                      <Link to={`${basePath}/${p.id}`}>{t('common.edit')}</Link>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <Pagination page={products.data.page} pageSize={products.data.page_size} total={products.data.total} onPage={(p) => update({ page: String(p) })} />
        </>
      )}
    </>
  );
}

interface VariantRow {
  id?: string;
  sku: string;
  size: string;
  color: string;
  price_vnd: string;
  stock: string;
}

interface ImageRow {
  url: string;
  alt: string;
}

interface Draft {
  name: string;
  description: string;
  category_id: string;
  status: ProductStatus;
  variants: VariantRow[];
  images: ImageRow[];
}

const emptyVariant = (): VariantRow => ({ sku: '', size: '', color: '', price_vnd: '', stock: '0' });

function toDraft(p?: ProductDetail): Draft {
  if (!p) return { name: '', description: '', category_id: '', status: 'DRAFT', variants: [emptyVariant()], images: [] };
  return {
    name: p.name,
    description: p.description,
    category_id: p.category.id,
    status: p.status,
    variants: p.variants.map((v) => ({ id: v.id, sku: v.sku, size: v.size ?? '', color: v.color ?? '', price_vnd: String(v.price_vnd), stock: String(v.stock) })),
    images: [...p.images].sort((a, b) => a.position - b.position).map((i) => ({ url: i.url, alt: i.alt })),
  };
}

type Errors = Record<string, string>;

export function validateDraft(d: Draft): Errors {
  const errors: Errors = {};
  const put = (key: string, msg: string | null) => {
    if (msg) errors[key] = msg;
  };
  // Mirrors ProductInput::normalize in backend/src/domain/catalog.rs.
  put('name', validateLength(d.name, 2, 200));
  put('description', validateLength(d.description, 0, 10000));
  if (!d.category_id) errors.category_id = t('common.required');
  if (d.variants.length < 1 || d.variants.length > LIMITS.maxVariants) errors.variants = t('validation.variants');
  if (d.images.length > LIMITS.maxImages) errors.images = t('validation.images');
  const skus = new Set<string>();
  const combos = new Set<string>();
  d.variants.forEach((v, i) => {
    put(`variants.${i}.sku`, validateLength(v.sku, 1, 64));
    const sku = v.sku.trim().toLowerCase();
    if (sku && skus.has(sku)) errors[`variants.${i}.sku`] = t('validation.skuUnique');
    skus.add(sku);
    const combo = `${v.size.trim()}|${v.color.trim()}`;
    if (combos.has(combo)) errors[`variants.${i}.color`] = t('validation.comboUnique');
    combos.add(combo);
    put(`variants.${i}.size`, validateLength(v.size, 0, 20));
    put(`variants.${i}.color`, validateLength(v.color, 0, 30));
    put(`variants.${i}.price_vnd`, validateIntRange(v.price_vnd, 0, LIMITS.maxPriceVnd));
    put(`variants.${i}.stock`, validateIntRange(v.stock, 0, LIMITS.maxStock));
  });
  d.images.forEach((img, i) => {
    put(`images.${i}.url`, validateImageUrl(img.url) ?? validateLength(img.url, 1, 500));
    put(`images.${i}.alt`, validateLength(img.alt, 1, 200));
  });
  return errors;
}

function toInput(d: Draft): ProductInput {
  return {
    name: d.name.trim(),
    description: d.description.trim(),
    category_id: d.category_id,
    status: d.status,
    variants: d.variants.map((v) => ({
      id: v.id,
      sku: v.sku.trim(),
      size: v.size.trim() || null,
      color: v.color.trim() || null,
      price_vnd: Number(v.price_vnd),
      stock: Number(v.stock),
    })),
    images: d.images.map((img, position) => ({ url: img.url.trim(), alt: img.alt.trim(), position })),
  };
}

function ProductForm({ product, basePath }: { product?: ProductDetail; basePath: string }) {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const toast = useToast();
  const categories = useCategories();
  const [draft, setDraft] = useState<Draft>(() => toDraft(product));
  const [errors, setErrors] = useState<Errors>({});
  const save = useMutation({
    mutationFn: (input: ProductInput) => (product ? sellerApi.update(product.id, input) : sellerApi.create(input)),
    onSuccess: (saved) => {
      queryClient.invalidateQueries({ queryKey: ['seller-products'] });
      queryClient.invalidateQueries({ queryKey: ['products'] });
      queryClient.invalidateQueries({ queryKey: ['product'] });
      queryClient.setQueryData(keys.sellerProduct(saved.id), saved);
      toast('success', t('seller.saved'));
      navigate(basePath);
    },
  });

  const setField = <K extends keyof Draft>(key: K, value: Draft[K]) => setDraft((d) => ({ ...d, [key]: value }));
  const setVariant = (i: number, key: keyof VariantRow, value: string) =>
    setDraft((d) => ({ ...d, variants: d.variants.map((v, j) => (j === i ? { ...v, [key]: value } : v)) }));
  const setImage = (i: number, key: keyof ImageRow, value: string) => setDraft((d) => ({ ...d, images: d.images.map((img, j) => (j === i ? { ...img, [key]: value } : img)) }));

  const submit = (e: FormEvent) => {
    e.preventDefault();
    const found = validateDraft(draft);
    setErrors(found);
    if (Object.keys(found).length === 0) save.mutate(toInput(draft));
  };
  const serverField = fieldOf(save.error);
  const leaves = (categories.data ?? []).filter((c) => c.parent_id !== null);

  return (
    <form className="stack" onSubmit={submit} noValidate>
      <section className="card stack">
        <TextField label={t('seller.name')} value={draft.name} maxLength={200} onChange={(e) => setField('name', e.target.value)} error={errors.name} required />
        <TextArea label={t('seller.description')} value={draft.description} maxLength={10000} onChange={(e) => setField('description', e.target.value)} error={errors.description} />
        <div className="form-grid">
          <SelectField label={t('seller.category')} value={draft.category_id} onChange={(e) => setField('category_id', e.target.value)} error={errors.category_id} required>
            <option value="">—</option>
            {leaves.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </SelectField>
          <SelectField label={t('seller.status')} value={draft.status} onChange={(e) => setField('status', e.target.value as ProductStatus)}>
            {STATUSES.map((s) => (
              <option key={s} value={s}>
                {t(`productStatus.${s}`)}
              </option>
            ))}
          </SelectField>
        </div>
      </section>
      <section className="card stack" aria-labelledby="variants-title">
        <div className="spread">
          <h2 id="variants-title">{t('seller.variants')}</h2>
          <Button variant="secondary" size="sm" disabled={draft.variants.length >= LIMITS.maxVariants} onClick={() => setField('variants', [...draft.variants, emptyVariant()])}>
            {t('seller.addVariant')}
          </Button>
        </div>
        {errors.variants && <p className="field__error">{errors.variants}</p>}
        {draft.variants.map((v, i) => (
          <fieldset key={v.id ?? `new-${i}`} className="form-grid" style={{ border: '1px solid var(--color-border)', borderRadius: 8, padding: 12 }}>
            <legend className="small muted">#{i + 1}</legend>
            <TextField label={t('seller.sku')} value={v.sku} maxLength={64} onChange={(e) => setVariant(i, 'sku', e.target.value)} error={errors[`variants.${i}.sku`]} required />
            <TextField label={t('seller.size')} value={v.size} maxLength={20} onChange={(e) => setVariant(i, 'size', e.target.value)} error={errors[`variants.${i}.size`]} />
            <TextField label={t('seller.color')} value={v.color} maxLength={30} onChange={(e) => setVariant(i, 'color', e.target.value)} error={errors[`variants.${i}.color`]} />
            <TextField
              label={t('seller.price')}
              inputMode="numeric"
              value={v.price_vnd}
              onChange={(e) => setVariant(i, 'price_vnd', e.target.value.replace(/\D/g, ''))}
              error={errors[`variants.${i}.price_vnd`]}
              required
            />
            <TextField
              label={t('seller.stock')}
              inputMode="numeric"
              value={v.stock}
              onChange={(e) => setVariant(i, 'stock', e.target.value.replace(/\D/g, ''))}
              error={errors[`variants.${i}.stock`]}
              required
            />
            <div style={{ alignSelf: 'end' }}>
              <Button
                variant="ghost"
                size="sm"
                aria-label={t('seller.removeRow', { n: i + 1 })}
                disabled={draft.variants.length <= 1}
                onClick={() => setField('variants', draft.variants.filter((_, j) => j !== i))}
              >
                {t('common.delete')}
              </Button>
            </div>
          </fieldset>
        ))}
      </section>
      <section className="card stack" aria-labelledby="images-title">
        <div className="spread">
          <h2 id="images-title">{t('seller.images')}</h2>
          <Button variant="secondary" size="sm" disabled={draft.images.length >= LIMITS.maxImages} onClick={() => setField('images', [...draft.images, { url: '', alt: '' }])}>
            {t('seller.addImage')}
          </Button>
        </div>
        {errors.images && <p className="field__error">{errors.images}</p>}
        {draft.images.map((img, i) => (
          <div key={i} className="form-grid">
            <TextField label={t('seller.imageUrl')} value={img.url} maxLength={500} onChange={(e) => setImage(i, 'url', e.target.value)} error={errors[`images.${i}.url`]} placeholder="https://" />
            <div className="row" style={{ alignItems: 'flex-end', flexWrap: 'nowrap' }}>
              <TextField label={t('seller.imageAlt')} value={img.alt} maxLength={200} onChange={(e) => setImage(i, 'alt', e.target.value)} error={errors[`images.${i}.alt`]} />
              <Button variant="ghost" size="sm" aria-label={t('seller.removeRow', { n: i + 1 })} onClick={() => setField('images', draft.images.filter((_, j) => j !== i))}>
                {t('common.delete')}
              </Button>
            </div>
          </div>
        ))}
      </section>
      {save.error &&
        (isApiError(save.error, 'VALIDATION_FAILED') && serverField ? (
          <p className="alert alert--danger" role="alert">
            {t('error.VALIDATION_FAILED')} ({serverField})
          </p>
        ) : (
          <InlineError error={save.error} />
        ))}
      <div className="row">
        <Button type="submit" size="lg" loading={save.isPending}>
          {t('common.save')}
        </Button>
        <Link to={basePath} className="btn btn--secondary btn--lg">
          {t('common.cancel')}
        </Link>
      </div>
    </form>
  );
}

export function ProductEditorPage({ basePath = '/seller/products' }: { basePath?: string }) {
  const { id } = useParams();
  const isNew = !id || id === 'new';
  usePageTitle(isNew ? t('seller.newProduct') : t('seller.editProduct'));
  const product = useQuery({ queryKey: keys.sellerProduct(id ?? 'new'), queryFn: () => sellerApi.product(id as string), enabled: !isNew });
  if (isNew) {
    return (
      <>
        <h1>{t('seller.newProduct')}</h1>
        <ProductForm basePath={basePath} />
      </>
    );
  }
  if (product.isPending) return <LoadingBlock lines={10} />;
  if (product.isError) {
    if (isApiError(product.error, 'NOT_FOUND') || isApiError(product.error, 'VALIDATION_FAILED')) return <NotFoundPage />;
    return <ErrorState error={product.error} onRetry={() => product.refetch()} />;
  }
  return (
    <>
      <div className="spread">
        <h1>{t('seller.editProduct')}</h1>
        {product.data.status === 'ACTIVE' && <Link to={`/p/${product.data.slug}`}>{product.data.slug}</Link>}
      </div>
      <ProductForm key={product.data.id} product={product.data} basePath={basePath} />
    </>
  );
}
