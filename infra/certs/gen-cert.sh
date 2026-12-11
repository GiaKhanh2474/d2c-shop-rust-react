#!/bin/sh
# Generates a self-signed development certificate for HTTPS (NFR-007).
# Usage: sh infra/certs/gen-cert.sh [hostname]   (default: localhost)
# The nginx container also runs this automatically on start when no certificate exists.
# For a real deployment, replace cert.pem / key.pem with a CA-issued certificate (e.g. Let's Encrypt).
set -eu

dir="${CERT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
host="${1:-${TLS_HOSTNAME:-localhost}}"

if [ -s "$dir/cert.pem" ] && [ -s "$dir/key.pem" ]; then
  echo "Certificate already present in $dir"
  exit 0
fi

openssl req -x509 -newkey rsa:2048 -sha256 -days 825 -nodes \
  -keyout "$dir/key.pem" -out "$dir/cert.pem" \
  -subj "/CN=$host" \
  -addext "subjectAltName=DNS:$host,DNS:localhost,IP:127.0.0.1" \
  -addext "extendedKeyUsage=serverAuth"
chmod 600 "$dir/key.pem"
echo "Self-signed certificate for $host written to $dir"
