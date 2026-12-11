#!/bin/sh
# Runs from the nginx image entrypoint before nginx starts. If no certificate is mounted at
# /etc/nginx/certs, generates a self-signed one for TLS_HOSTNAME (default: localhost) so the
# site is still served only over HTTPS. Replace with a CA-issued certificate in production.
set -eu

dir=/etc/nginx/certs
host="${TLS_HOSTNAME:-localhost}"

if [ -s "$dir/cert.pem" ] && [ -s "$dir/key.pem" ]; then
  exit 0
fi

mkdir -p "$dir"
openssl req -x509 -newkey rsa:2048 -sha256 -days 825 -nodes \
  -keyout "$dir/key.pem" -out "$dir/cert.pem" \
  -subj "/CN=$host" \
  -addext "subjectAltName=DNS:$host,DNS:localhost,IP:127.0.0.1" \
  -addext "extendedKeyUsage=serverAuth" 2>/dev/null
chmod 600 "$dir/key.pem"
echo "20-self-signed-cert: generated a self-signed certificate for $host"
