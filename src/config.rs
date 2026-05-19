use std::{collections::HashMap, env};

use anyhow::{Context, bail};
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub bind: String,
    pub public_base_url: Option<String>,
    pub database_url: String,
    pub pid: String,
    pub key: String,
    pub merchant_name: String,
    pub admin_token: String,
    pub allowed_methods: Vec<String>,
    pub payment_instructions: HashMap<String, PaymentInstruction>,
    pub payment_note: Option<String>,
    pub checkout_mode: CheckoutMode,
    pub notify_timeout_secs: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PaymentInstruction {
    pub method: String,
    pub label: String,
    pub qr_url: Option<String>,
    pub account: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckoutMode {
    Sandbox,
    Manual,
}

impl CheckoutMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sandbox => "sandbox",
            Self::Manual => "manual",
        }
    }

    fn parse(value: &str) -> anyhow::Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "sandbox" => Ok(Self::Sandbox),
            "manual" => Ok(Self::Manual),
            other => bail!("invalid LUCKYPAY_CHECKOUT_MODE: {other}"),
        }
    }
}

impl AppConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let bind = env_or("LUCKYPAY_BIND", "127.0.0.1:3100");
        let database_url = env_or("LUCKYPAY_DATABASE_URL", "sqlite://luckypay.db?mode=rwc");
        let pid = env_or("LUCKYPAY_PID", "10001");
        let key = env_or("LUCKYPAY_KEY", "change-me");
        let merchant_name = env_or("LUCKYPAY_MERCHANT_NAME", "LuckyPay");
        let admin_token = env_or("LUCKYPAY_ADMIN_TOKEN", "luckypay-admin");
        let public_base_url = env::var("LUCKYPAY_PUBLIC_BASE_URL")
            .ok()
            .map(|value| value.trim().trim_end_matches('/').to_string())
            .filter(|value| !value.is_empty());
        let checkout_mode = CheckoutMode::parse(&env_or("LUCKYPAY_CHECKOUT_MODE", "sandbox"))?;
        let notify_timeout_secs = env_or("LUCKYPAY_NOTIFY_TIMEOUT_SECS", "8")
            .parse::<u64>()
            .context("parse LUCKYPAY_NOTIFY_TIMEOUT_SECS")?;

        let allowed_methods = env_or("LUCKYPAY_METHODS", "alipay,wxpay")
            .split(',')
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>();

        if allowed_methods.is_empty() {
            bail!("LUCKYPAY_METHODS must contain at least one method");
        }

        let payment_note = optional_env("LUCKYPAY_PAYMENT_NOTE");
        let payment_instructions = allowed_methods
            .iter()
            .map(|method| {
                let env_prefix = method_env_prefix(method);
                let instruction = PaymentInstruction {
                    method: method.clone(),
                    label: optional_env(&format!("LUCKYPAY_{env_prefix}_LABEL"))
                        .unwrap_or_else(|| default_method_label(method).to_string()),
                    qr_url: optional_env(&format!("LUCKYPAY_{env_prefix}_QR_URL")),
                    account: optional_env(&format!("LUCKYPAY_{env_prefix}_ACCOUNT")),
                    note: optional_env(&format!("LUCKYPAY_{env_prefix}_NOTE")),
                };
                (method.clone(), instruction)
            })
            .collect::<HashMap<_, _>>();

        Ok(Self {
            bind,
            public_base_url,
            database_url,
            pid,
            key,
            merchant_name,
            admin_token,
            allowed_methods,
            payment_instructions,
            payment_note,
            checkout_mode,
            notify_timeout_secs,
        })
    }

    pub fn method_allowed(&self, method: &str) -> bool {
        self.allowed_methods
            .iter()
            .any(|allowed| allowed == &method.to_ascii_lowercase())
    }

    pub fn payment_instruction(&self, method: &str) -> Option<&PaymentInstruction> {
        self.payment_instructions.get(&method.to_ascii_lowercase())
    }
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

fn optional_env(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn method_env_prefix(method: &str) -> String {
    method
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn default_method_label(method: &str) -> &str {
    match method {
        "alipay" => "支付宝",
        "wxpay" => "微信支付",
        other => other,
    }
}
