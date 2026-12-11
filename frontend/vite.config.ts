import { existsSync, readFileSync } from 'node:fs';
import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';

// The site is HTTPS-only. The dev server reuses the self-signed certificate from
// infra/certs (sh infra/certs/gen-cert.sh) and proxies /api to the HTTPS nginx entry point.
const certDir = new URL('../infra/certs/', import.meta.url);
const cert = new URL('cert.pem', certDir);
const key = new URL('key.pem', certDir);
const https = existsSync(cert) && existsSync(key) ? { cert: readFileSync(cert), key: readFileSync(key) } : undefined;

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    https,
    proxy: {
      '/api': {
        target: process.env.VITE_API_PROXY ?? 'https://localhost',
        changeOrigin: true,
        secure: false,
      },
    },
  },
  build: {
    target: 'es2022',
    sourcemap: false,
  },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
