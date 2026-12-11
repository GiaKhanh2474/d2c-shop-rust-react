#!/bin/sh
# Creates .env from .env.example and fills every empty secret with a random value.
# Usage (from the repository root): sh infra/init-env.sh
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
example="$root/.env.example"
target="$root/.env"

if [ -f "$target" ]; then
  echo ".env already exists; leaving it unchanged." >&2
  exit 0
fi

random_hex() {
  if command -v openssl >/dev/null 2>&1; then
    openssl rand -hex "$1"
  else
    head -c "$1" /dev/urandom | od -An -tx1 | tr -d ' \n'
  fi
}

while IFS= read -r line || [ -n "$line" ]; do
  case "$line" in
    POSTGRES_PASSWORD= | REDIS_PASSWORD= | FAKE_WEBHOOK_SECRET=)
      echo "${line}$(random_hex 24)" ;;
    JWT_SECRET=)
      echo "${line}$(random_hex 32)" ;;
    SEED_ADMIN_PASSWORD= | SEED_DEMO_PASSWORD=)
      echo "${line}Mam-$(random_hex 8)" ;;
    *)
      echo "$line" ;;
  esac
done < "$example" > "$target"

chmod 600 "$target" 2>/dev/null || true
echo "Created .env with random secrets."
echo "Admin login: $(grep '^SEED_ADMIN_EMAIL=' "$target" | cut -d= -f2) / $(grep '^SEED_ADMIN_PASSWORD=' "$target" | cut -d= -f2)"
echo "Demo password (buyer@example.com, seller@example.com): $(grep '^SEED_DEMO_PASSWORD=' "$target" | cut -d= -f2)"
