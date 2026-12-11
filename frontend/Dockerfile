# Frontend build + nginx TLS entry point (infra/docker-compose.yml service "nginx").
# nginx.conf and the certificate directory are mounted by compose; when no certificate exists,
# docker/20-self-signed-cert.sh creates a self-signed one so the site is always served over HTTPS.

FROM node:24-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY . .
RUN npm run build

FROM nginx:1.27-alpine
RUN apk add --no-cache openssl \
  && mkdir -p /etc/nginx/certs
COPY docker/20-self-signed-cert.sh /docker-entrypoint.d/20-self-signed-cert.sh
RUN chmod 755 /docker-entrypoint.d/20-self-signed-cert.sh
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 80 443
