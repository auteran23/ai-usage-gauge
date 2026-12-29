use crate::snapshot::{ProviderAccount, UsageWindow};
use serde::Deserialize;
use std::path::PathBuf;

const PROVIDER: &str = "openai";
const PRODUCT: &str = "ChatGPT (Codex)";

#[derive(Deserialize)]
struct AuthFile {
    tokens: Option<Tokens>,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
}

#[derive(Deserialize)]
struct WhamUsage {
    plan_type: Option<String>,
    rate_limit: Option<RateLimit>,
}

#[derive(Deserialize)]
struct RateLimit {
    primary_window: Option<WindowBlock>,
    secondary_window: Option<WindowBlock>,
}

#[derive(Deserialize)]
struct WindowBlock {
    used_percent: f64,
    reset_after_seconds: Option<i64>,
}

fn auth_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".codex").join("auth.json"))
}

fn seconds_from_now_to_iso(seconds: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::seconds(seconds)).to_rfc3339()
}

pub async fn fetch() -> ProviderAccount {
    let path = match auth_path() {
        Some(p) => p,
        None => {
            return ProviderAccount::error(PROVIDER, PRODUCT, "홈 디렉터리를 찾을 수 없습니다".into())
        }
    };

    let raw = match tokio::fs::read_to_string(&path).await {
        Ok(r) => r,
        Err(_) => {
            return ProviderAccount::auth_required(
                PROVIDER,
                PRODUCT,
                "~/.codex/auth.json 없음 — 터미널에서 `codex login` 필요".into(),
            )
        }
    };

    let auth: AuthFile = match serde_json::from_str(&raw) {
        Ok(a) => a,
        Err(e) => return ProviderAccount::error(PROVIDER, PRODUCT, format!("자격 파일 파싱 실패: {e}")),
    };

    let token = match auth.tokens {
        Some(t) => t.access_token,
        None => return ProviderAccount::auth_required(PROVIDER, PRODUCT, "액세스 토큰 없음".into()),
    };

    let client = reqwest::Client::new();
    let resp = client
        .get("https://chatgpt.com/backend-api/wham/usage")
        .bearer_auth(&token)
        .send()
        .await;

    let resp = match resp {
        Ok(r) => r,
        Err(e) => return ProviderAccount::error(PROVIDER, PRODUCT, format!("네트워크 오류: {e}")),
    };

    if resp.status() == reqwest::StatusCode::UNAUTHORIZED || resp.status() == reqwest::StatusCode::FORBIDDEN {
        return ProviderAccount::auth_required(
            PROVIDER,
            PRODUCT,
            "토큰 만료 — 터미널에서 `codex login` 필요".into(),
        );
    }
    if !resp.status().is_success() {
        return ProviderAccount::error(PROVIDER, PRODUCT, format!("서버 응답 오류: HTTP {}", resp.status()));
    }

    let body: WhamUsage = match resp.json().await {
        Ok(b) => b,
        Err(e) => return ProviderAccount::error(PROVIDER, PRODUCT, format!("응답 파싱 실패: {e}")),
    };

    let mut windows = Vec::new();
    if let Some(rl) = body.rate_limit {
        if let Some(w) = rl.primary_window {
            windows.push(UsageWindow {
                id: "primary".into(),
                label: "기본 한도".into(),
                used_percent: w.used_percent,
                resets_at: w.reset_after_seconds.map(seconds_from_now_to_iso),
            });
        }
        if let Some(w) = rl.secondary_window {
            windows.push(UsageWindow {
                id: "secondary".into(),
                label: "추가 한도".into(),
                used_percent: w.used_percent,
                resets_at: w.reset_after_seconds.map(seconds_from_now_to_iso),
            });
        }
    }

    let product = match body.plan_type {
        Some(plan) => format!("{PRODUCT} · {plan}"),
        None => PRODUCT.into(),
    };

    ProviderAccount {
        provider: PROVIDER.into(),
        product,
        status: "ok".into(),
        confidence: "server_reported".into(),
        browser_usage_included: Some(true),
        windows,
        error: None,
    }
}
