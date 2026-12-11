// k6 load test for NFR-015: catalog read p95 < 200 ms at 100 concurrent users.
// Run against the full stack (docker compose up --build), which serves HTTPS on localhost:
//   k6 run docs/test/k6/catalog.js
//   k6 run -e BASE_URL=https://shop.example.com docs/test/k6/catalog.js
// Uses the seeded catalog (22 demo products + SEED_BULK_PRODUCTS bulk products "mau-{n}").

import http from 'k6/http';
import { check, group, sleep } from 'k6';
import { Trend } from 'k6/metrics';

const BASE = (__ENV.BASE_URL || 'https://localhost').replace(/\/$/, '');
const BULK = Number(__ENV.BULK_PRODUCTS || 2000);

export const options = {
  insecureSkipTLSVerify: true, // local self-signed certificate only
  scenarios: {
    catalog: {
      executor: 'ramping-vus',
      startVUs: 0,
      stages: [
        { duration: '15s', target: 100 },
        { duration: '60s', target: 100 },
        { duration: '5s', target: 0 },
      ],
      gracefulRampDown: '5s',
    },
  },
  thresholds: {
    'http_req_duration{kind:catalog}': ['p(95)<200'],
    http_req_failed: ['rate<0.01'],
    checks: ['rate>0.99'],
  },
  summaryTrendStats: ['avg', 'min', 'med', 'p(90)', 'p(95)', 'p(99)', 'max'],
};

const listing = new Trend('catalog_listing_ms', true);
const detail = new Trend('catalog_detail_ms', true);

const SORTS = ['newest', 'price_asc', 'price_desc', 'rating', 'best_selling'];
const QUERIES = ['áo', 'quần', 'giày', 'túi', 'mẫu', 'cotton'];
const FALLBACK_CATEGORIES = ['ao-thun-nam', 'giay-the-thao', 'tui-xach'];

const pick = (list) => list[Math.floor(Math.random() * list.length)];
const tags = { kind: 'catalog' };

export function setup() {
  const res = http.get(`${BASE}/api/v1/categories`, { tags });
  check(res, { 'categories 200': (r) => r.status === 200 });
  const slugs = res.status === 200 ? res.json().map((c) => c.slug) : [];
  return { categories: slugs.length > 0 ? slugs : FALLBACK_CATEGORIES };
}

export default function (data) {
  group('listing', () => {
    const roll = Math.random();
    let url = `${BASE}/api/v1/products?page=${1 + Math.floor(Math.random() * 5)}&page_size=20&sort=${pick(SORTS)}`;
    if (roll < 0.3) url += `&q=${encodeURIComponent(pick(QUERIES))}`;
    else if (roll < 0.6) url += `&category=${pick(data.categories)}`;
    else if (roll < 0.7) url += '&min_price=100000&max_price=500000';
    const res = http.get(url, { tags });
    listing.add(res.timings.duration);
    check(res, { 'listing 200': (r) => r.status === 200, 'listing has items': (r) => Array.isArray(r.json('items')) });
  });

  group('detail', () => {
    const slug = `mau-${1 + Math.floor(Math.random() * BULK)}`;
    const res = http.get(`${BASE}/api/v1/products/${slug}`, { tags });
    detail.add(res.timings.duration);
    check(res, { 'detail 200': (r) => r.status === 200 });
  });

  sleep(0.2 + Math.random() * 0.3);
}

export function handleSummary(data) {
  return {
    'docs/test/k6/summary.json': JSON.stringify(data, null, 2),
    stdout: textSummary(data),
  };
}

function textSummary(data) {
  const m = data.metrics['http_req_duration{kind:catalog}'] || data.metrics.http_req_duration;
  const v = m ? m.values : {};
  const fmt = (x) => (x === undefined ? 'n/a' : `${x.toFixed(1)} ms`);
  return [
    'Catalog load test (100 VUs)',
    `  requests: ${data.metrics.http_reqs ? data.metrics.http_reqs.values.count : 0}`,
    `  p95: ${fmt(v['p(95)'])}  p99: ${fmt(v['p(99)'])}  avg: ${fmt(v.avg)}  max: ${fmt(v.max)}`,
    `  failed: ${data.metrics.http_req_failed ? (data.metrics.http_req_failed.values.rate * 100).toFixed(2) : 'n/a'}%`,
    '',
  ].join('\n');
}
