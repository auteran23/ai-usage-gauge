use crate::snapshot::{ProviderAccount, UsageWindow};
use crate::tokenfile::{atomic_write, Cooldown};
use serde::Deserialize;
use serde_json::Value;
use std::path::PathBuf;

const PROVIDER: &str = "anthropic";
const PRODUCT: &str = "Claude Code";
// 공식 Claude Code CLI가 쓰는 OAuth refresh 엔드포인트/client_id (CLI 번들 기준, 비공개 API).
const REFRESH_URL: &str = "https://console.anthropic.com/v1/oauth/token";
const CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
const EXPIRY_SOON_MS: i64 = 5 * 60 * 1000; // 만료 5분 전부터 선제 갱신 시도
const COOLDOWN_MINUTES: i64 = 30;

#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "Claude Code-credentials";

static COOLDOWN: Cooldown = Cooldown::new();

#[derive(Deserialize, Default)]
struct UsageResponse {
    five_hour: Option<WindowBlock>,
    seven_day: Option<WindowBlock>,
}

#[derive(Deserialize)]
struct WindowBlock {
    utilization: Option<f64>,
    utilization_precise: Option<f64>,
    resets_at: Option<String>,
}

enum CredentialSource {
    File(PathBuf),
    #[cfg(target_os = "macos")]
    Keychain,
}

fn credentials_file_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".claude").join(".credentials.json"))
}

// 파일을 우선 시도하고, macOS에서 파일이 없으면 Keychain을 폴백으로 읽는다.
async fn load_credentials() -> Result<(CredentialSource, Value), ()> {
    if let Some(path) = credentials_file_path() {
        if let Ok(raw) = tokio::fs::read_to_string(&path).await {
            if let Ok(doc) = serde_json::from_str(&raw) {
                return Ok((CredentialSource::File(path), doc));
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(doc) = read_macos_keychain().await {
            return Ok((CredentialSource::Keychain, doc));
        }
    }

    Err(())
}

#[cfg(target_os = "macos")]
async fn read_macos_keychain() -> Option<Value> {
    let output = tokio::process::Command::new("security")
        .args(["find-generic-password", "-s", KEYCHAIN_SERVICE, "-w"])
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        return None;
    }
    serde_json::from_str(&raw).ok()
}

fn access_token(doc: &Value) -> Option<String> {
    doc.get("claudeAiOauth")?.get("accessToken")?.as_str().map(str::to_string)
}

fn refresh_token(doc: &Value) -> Option<String> {
    doc.get("claudeAiOauth")?.get("refreshToken")?.as_str().map(str::to_string)
}

fn expires_at_ms(doc: &Value) -> Option<i64> {
    doc.get("claudeAiOauth")?.get("expiresAt")?.as_i64()
}

// refresh_token으로 새 accessToken을 받아온다. 파일 소스면 같은 파일에 원자적으로 반영한다.
// macOS Keychain 소스는 계정명이 달라 잘못 쓰면 중복/모호한 항목이 생겨 공식 `claude` 로그인을
// 깨뜨릴 위험이 있으므로, 이번 fetch 동안만 메모리에서 쓰고 디스크/Keychain에는 쓰지 않는다
// (Keychain 영구 저장이 필요하면 Mac에서 `claude auth login`으로 재로그인해야 한다).
async fn refresh(source: &CredentialSource, doc: &mut Value, refresh_token_value: &str) -> Result<String, String> {
    let client = reqwest::Client::new();
    let resp = client
        .post(REFRESH_URL)
        .json(&serde_json::json!({
            "grant_type": "refresh_token",
            "refresh_token": refresh_token_value,
            "client_id": CLIENT_ID,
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
    let new_refresh = body.get("refresh_token").and_then(|v| v.as_str());
    let expires_in = body.get("expires_in").and_then(|v| v.as_i64());

    if let Some(oauth) = doc.get_mut("claudeAiOauth") {
        oauth["accessToken"] = Value::String(new_access.clone());
        if let Some(rt) = new_refresh {
            oauth["refreshToken"] = Value::String(rt.to_string());
        }
        if let Some(exp) = expires_in {
            oauth["expiresAt"] = Value::from(chrono::Utc::now().timestamp_millis() + exp * 1000);
        }
    }

    match source {
        CredentialSource::File(path) => {
            let out = serde_json::to_string_pretty(doc).map_err(|e| format!("직렬화 실패: {e}"))?;
            atomic_write(path, &out).map_err(|e| format!("파일 쓰기 실패: {e}"))?;
        }
        #[cfg(target_os = "macos")]
        CredentialSource::Keychain => {}
    }

    Ok(new_access)
}

pub async fn fetch() -> ProviderAccount {
    let (source, mut doc) = match load_credentials().await {
        Ok(v) => v,
        Err(()) => {
            return ProviderAccount::auth_required(
                PROVIDER,
                PRODUCT,
                "~/.claude/.credentials.json 없음 — 터미널에서 `claude auth login` 필요".into(),
            )
        }
    };

    let Some(mut token) = access_token(&doc) else {
        return ProviderAccount::auth_required(PROVIDER, PRODUCT, "OAuth 토큰 없음".into());
    };
    let mut refresh_token_value = refresh_token(&doc);

    // 만료 임박 시 선제 갱신 (폴링당 최대 1회, 실패 시 쿨다운 동안 재시도하지 않음)
    if let Some(exp_ms) = expires_at_ms(&doc) {
        let remaining = exp_ms - chrono::Utc::now().timestamp_millis();
        if remaining < EXPIRY_SOON_MS && !COOLDOWN.active() {
            if let Some(rt) = &refresh_token_value {
                match refresh(&source, &mut doc, rt).await {
                    Ok(new_token) => {
                        token = new_token;
                        COOLDOWN.clear();
                        // refresh_token이 회전되었을 수 있으므로, 같은 폴링 안에서 또 갱신이
                        // 필요해질 경우를 대비해 최신 값으로 갱신해 둔다.
                        refresh_token_value = refresh_token(&doc);
                    }
                    Err(_) => COOLDOWN.start(COOLDOWN_MINUTES),
                }
            }
        }
    }

    let client = reqwest::Client::new();
    let mut resp = client
        .get("https://api.anthropic.com/api/oauth/usage")
        .bearer_auth(&token)
        .header("anthropic-beta", "oauth-2025-04-20")
        .send()
        .await;

    // 401/403이면 (쿨다운 중이 아닐 때) 갱신 후 같은 폴링 안에서 1회만 재시도
    if let Ok(r) = &resp {
        let unauthorized =
            r.status() == reqwest::StatusCode::UNAUTHORIZED || r.status() == reqwest::StatusCode::FORBIDDEN;
        if unauthorized && !COOLDOWN.active() {
            if let Some(rt) = &refresh_token_value {
                match refresh(&source, &mut doc, rt).await {
                    Ok(new_token) => {
                        token = new_token;
                        COOLDOWN.clear();
                        resp = client
                            .get("https://api.anthropic.com/api/oauth/usage")
                            .bearer_auth(&token)
                            .header("anthropic-beta", "oauth-2025-04-20")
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
            "토큰 만료 — 터미널에서 `claude auth login` 필요".into(),
        );
    }
    if !resp.status().is_success() {
        return ProviderAccount::error(PROVIDER, PRODUCT, format!("서버 응답 오류: HTTP {}", resp.status()));
    }

    let body: UsageResponse = match resp.json().await {
        Ok(b) => b,
        Err(e) => return ProviderAccount::error(PROVIDER, PRODUCT, format!("응답 파싱 실패: {e}")),
    };

    let mut windows = Vec::new();
    if let Some(w) = body.five_hour {
        windows.push(UsageWindow {
            id: "rolling_5h".into(),
            label: "5시간 롤링".into(),
            used_percent: w.utilization_precise.or(w.utilization).unwrap_or(0.0),
            resets_at: w.resets_at,
        });
    }
    if let Some(w) = body.seven_day {
        windows.push(UsageWindow {
            id: "rolling_7d".into(),
            label: "7일 주간".into(),
            used_percent: w.utilization_precise.or(w.utilization).unwrap_or(0.0),
            resets_at: w.resets_at,
        });
    }

    ProviderAccount {
        provider: PROVIDER.into(),
        product: PRODUCT.into(),
        status: "ok".into(),
        confidence: "server_reported".into(),
        browser_usage_included: Some(true),
        windows,
        error: None,
    }
}
