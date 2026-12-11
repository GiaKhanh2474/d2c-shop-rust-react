//! Configuration from environment variables only (NFR-006). No defaults for secrets.

use std::env;
use std::str::FromStr;

use anyhow::{bail, Context, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentProvider {
    Fake,
    Stripe,
    Vnpay,
}

impl PaymentProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            PaymentProvider::Fake => "fake",
            PaymentProvider::Stripe => "stripe",
            PaymentProvider::Vnpay => "vnpay",
        }
    }
}

#[derive(Clone)]
pub struct StripeConfig {
    pub secret_key: String,
    pub webhook_secret: String,
}

#[derive(Clone)]
pub struct VnpayConfig {
    pub tmn_code: String,
    pub hash_secret: String,
    pub pay_url: String,
}

#[derive(Clone)]
pub struct Config {
    pub bind_addr: String,
    pub database_url: String,
    pub db_max_connections: u32,
    pub redis_url: String,
    pub jwt_secret: String,
    pub access_ttl_secs: i64,
    pub refresh_ttl_secs: i64,
    pub public_base_url: String,
    pub frontend_url: String,
    pub trust_proxy: bool,
    pub payment_provider: PaymentProvider,
    pub fake_webhook_secret: Option<String>,
    pub stripe: Option<StripeConfig>,
    pub vnpay: Option<VnpayConfig>,
    pub seed_admin_email: Option<String>,
    pub seed_admin_password: Option<String>,
    pub seed_demo_data: bool,
    pub seed_demo_password: Option<String>,
    pub seed_bulk_products: u32,
    pub order_expiry_minutes: i64,
    pub run_migrations: bool,
    pub run_workers: bool,
    pub consumer_name: String,
    pub cache_ttl_secs: u64,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let jwt_secret = required("JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            bail!("JWT_SECRET must be at least 32 bytes");
        }
        let payment_provider = match optional("PAYMENT_PROVIDER").as_deref().unwrap_or("fake") {
            "fake" => PaymentProvider::Fake,
            "stripe" => PaymentProvider::Stripe,
            "vnpay" => PaymentProvider::Vnpay,
            other => bail!("PAYMENT_PROVIDER must be fake, stripe or vnpay (got {other})"),
        };
        let fake_webhook_secret = optional("FAKE_WEBHOOK_SECRET");
        if payment_provider == PaymentProvider::Fake && fake_webhook_secret.as_deref().is_none_or(|s| s.len() < 16) {
            bail!("FAKE_WEBHOOK_SECRET (at least 16 bytes) is required when PAYMENT_PROVIDER=fake");
        }
        let stripe = if payment_provider == PaymentProvider::Stripe {
            Some(StripeConfig {
                secret_key: required("STRIPE_SECRET_KEY")?,
                webhook_secret: required("STRIPE_WEBHOOK_SECRET")?,
            })
        } else {
            None
        };
        let vnpay = if payment_provider == PaymentProvider::Vnpay {
            Some(VnpayConfig {
                tmn_code: required("VNPAY_TMN_CODE")?,
                hash_secret: required("VNPAY_HASH_SECRET")?,
                pay_url: optional("VNPAY_PAY_URL")
                    .unwrap_or_else(|| "https://sandbox.vnpayment.vn/paymentv2/vpcpay.html".into()),
            })
        } else {
            None
        };
        let seed_admin_password = optional("SEED_ADMIN_PASSWORD");
        if seed_admin_password.as_deref().is_some_and(|p| p.len() < 12) {
            bail!("SEED_ADMIN_PASSWORD must be at least 12 characters");
        }

        Ok(Self {
            bind_addr: optional("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into()),
            database_url: required("DATABASE_URL")?,
            db_max_connections: number("DB_MAX_CONNECTIONS", 20)?,
            redis_url: required("REDIS_URL")?,
            jwt_secret,
            access_ttl_secs: number("ACCESS_TOKEN_TTL_SECS", 900)?,
            refresh_ttl_secs: number("REFRESH_TOKEN_TTL_SECS", 7 * 24 * 3600)?,
            public_base_url: https_url("PUBLIC_BASE_URL")?,
            frontend_url: https_url("FRONTEND_URL")?,
            trust_proxy: flag("TRUST_PROXY", false)?,
            payment_provider,
            fake_webhook_secret,
            stripe,
            vnpay,
            seed_admin_email: optional("SEED_ADMIN_EMAIL"),
            seed_admin_password,
            seed_demo_data: flag("SEED_DEMO_DATA", false)?,
            seed_demo_password: optional("SEED_DEMO_PASSWORD"),
            seed_bulk_products: number("SEED_BULK_PRODUCTS", 2000)?,
            order_expiry_minutes: number("ORDER_EXPIRY_MINUTES", 30)?,
            run_migrations: flag("RUN_MIGRATIONS", true)?,
            run_workers: flag("RUN_WORKERS", true)?,
            consumer_name: optional("CONSUMER_NAME")
                .or_else(|| optional("HOSTNAME"))
                .unwrap_or_else(|| "backend-local".into()),
            cache_ttl_secs: number("CACHE_TTL_SECS", 300)?,
        })
    }
}

fn optional(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Public URLs must be HTTPS (NFR-007): the site is only ever served over TLS terminated at nginx.
fn https_url(name: &str) -> Result<String> {
    let value = optional(name).unwrap_or_else(|| "https://localhost".into());
    check_https(name, &value)?;
    Ok(value.trim_end_matches('/').to_string())
}

fn check_https(name: &str, value: &str) -> Result<()> {
    let parsed = url::Url::parse(value).with_context(|| format!("{name} must be an absolute URL"))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        bail!("{name} must be an https:// URL (got {value})");
    }
    Ok(())
}

fn required(name: &str) -> Result<String> {
    optional(name).with_context(|| format!("environment variable {name} is required"))
}

fn flag(name: &str, default: bool) -> Result<bool> {
    match optional(name).as_deref() {
        None => Ok(default),
        Some("1" | "true" | "TRUE" | "yes") => Ok(true),
        Some("0" | "false" | "FALSE" | "no") => Ok(false),
        Some(other) => bail!("{name} must be true or false (got {other})"),
    }
}

fn number<T: FromStr>(name: &str, default: T) -> Result<T> {
    match optional(name) {
        None => Ok(default),
        Some(v) => v.parse().map_err(|_| anyhow::anyhow!("{name} must be a number (got {v})")),
    }
}

#[cfg(test)]
mod tests {
    use super::check_https;

    #[test]
    fn public_urls_must_be_https() {
        assert!(check_https("X", "https://localhost").is_ok());
        assert!(check_https("X", "https://shop.example.vn/app").is_ok());
        assert!(check_https("X", "http://shop.example.vn").is_err());
        assert!(check_https("X", "shop.example.vn").is_err());
        assert!(check_https("X", "ftp://shop.example.vn").is_err());
    }
}
