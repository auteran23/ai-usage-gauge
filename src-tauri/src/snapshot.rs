use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageSnapshot {
    pub schema_version: u32,
    pub collected_at: String, // ISO 8601 UTC
    pub accounts: Vec<ProviderAccount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderAccount {
    pub provider: String, // "anthropic" | "openai" | "google"
    pub product: String,
    pub status: String, // "ok" | "auth_required" | "error"
    pub confidence: String, // "server_reported" | "unknown"
    pub browser_usage_included: Option<bool>,
    pub windows: Vec<UsageWindow>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageWindow {
    pub id: String,
    pub label: String,
    pub used_percent: f64, // 0-100
    pub resets_at: Option<String>, // ISO 8601 UTC
}

impl ProviderAccount {
    pub fn error(provider: &str, product: &str, message: String) -> Self {
        Self {
            provider: provider.into(),
            product: product.into(),
            status: "error".into(),
            confidence: "unknown".into(),
            browser_usage_included: None,
            windows: vec![],
            error: Some(message),
        }
    }

    pub fn auth_required(provider: &str, product: &str, message: String) -> Self {
        Self {
            provider: provider.into(),
            product: product.into(),
            status: "auth_required".into(),
            confidence: "unknown".into(),
            browser_usage_included: None,
            windows: vec![],
            error: Some(message),
        }
    }
}
