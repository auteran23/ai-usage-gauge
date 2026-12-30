use crate::snapshot::{ProviderAccount, UsageWindow};
use crate::tokenfile::{atomic_write, Cooldown};
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

const PROVIDER: &str = "openai";
const PRODUCT: &str = "ChatGPT (Codex)";
// 공식 Codex CLI(openai/codex, codex-rs)가 쓰는 OAuth refresh 엔드포인트/client_id.
const REFRESH_URL: &str = "https://auth.openai.com/oauth/token";
const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const COOLDOWN_MINUTES: i64 = 30;

static COOLDOWN: Cooldown = Cooldown::new();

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

fn access_token(doc: &Value) -> Option<String> {
    doc.get("tokens")?.get("access_token")?.as_str().map(str::to_string)
}

fn refresh_token(doc: &Value) -> Option<String> {
    doc.get("tokens")?.get("refresh_token")?.as_str().map(str::to_string)
}

// refresh_token 그랜트로 새 access_token을 받아 ~/.codex/auth.json에 원자적으로 반영한다.
async fn refresh(path: &Path, doc: &mut Value, refresh_token_value: &str) -> Result<String, String> {
    let client = reqwest::Client::new();
    let resp = client
        .post(REFRESH_URL)
        .json(&serde_json::json!({
            "client_id": CLIENT_ID,
            "grant_type": "refresh_token",
            "refresh_token": refresh_token_value,
        }))
        .send()
        .await
        .map_err(|e| format!("갱신 네트워크 오류: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("갱신 실패: HTTP {}", resp.status()));
    }

    let body: Value = resp.json().await.map_err(|e| format!("갱신 응답 파싱 실패: {e}"))?;
    let new_access = body
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "갱신 응답에 access_token 없음".to_string())?
        .to_string();

    if let Some(tokens) = doc.get_mut("tokens") {
        tokens["access_token"] = Value::String(new_access.clone());
        if let Some(rt) = body.get("refresh_token").and_then(|v| v.as_str()) {
            tokens["refresh_token"] = Value::String(rt.to_string());
        }
        if let Some(id_token) = body.get("id_token").and_then(|v| v.as_str()) {
            tokens["id_token"] = Value::String(id_token.to_string());
        }
    }
    doc["last_refresh"] = Value::String(chrono::Utc::now().to_rfc3339());

    let out = serde_json::to_string_pretty(doc).map_err(|e| format!("직렬화 실패: {e}"))?;
    atomic_write(path, &out).map_err(|e| format!("파일 쓰기 실패: {e}"))?;

    Ok(new_access)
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

    let mut doc: Value = match serde_json::from_str(&raw) {
        Ok(d) => d,
        Err(e) => return ProviderAccount::error(PROVIDER, PRODUCT, format!("자격 파일 파싱 실패: {e}")),
    };

    let Some(mut token) = access_token(&doc) else {
        return ProviderAccount::auth_required(PROVIDER, PRODUCT, "액세스 토큰 없음".into());
    };
    let refresh_token_value = refresh_token(&doc);

    let client = reqwest::Client::new();
    let mut resp = client
        .get("https://chatgpt.com/backend-api/wham/usage")
        .bearer_auth(&token)
        .send()
        .await;

    // 401/403이면 (쿨다운 중이 아닐 때) 갱신 후 같은 폴링 안에서 1회만 재시도
    if let Ok(r) = &resp {
        let unauthorized =
            r.status() == reqwest::StatusCode::UNAUTHORIZED || r.status() == reqwest::StatusCode::FORBIDDEN;
        if unauthorized && !COOLDOWN.active() {
            if let Some(rt) = &refresh_token_value {
                match refresh(&path, &mut doc, rt).await {
                    Ok(new_token) => {
                        token = new_token;
                        COOLDOWN.clear();
                        resp = client
                            .get("https://chatgpt.com/backend-api/wham/usage")
                            .bearer_auth(&token)
                            .send()
                            .await;
                    }
                    Err(_) => COOLDOWN.start(COOLDOWN_MINUTES),
                }
            }
        }
    }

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
