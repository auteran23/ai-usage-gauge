use crate::snapshot::{ProviderAccount, UsageWindow};
use serde::Deserialize;
use std::path::PathBuf;

const PROVIDER: &str = "anthropic";
const PRODUCT: &str = "Claude Code";

#[derive(Deserialize)]
struct Credentials {
    #[serde(rename = "claudeAiOauth")]
    claude_ai_oauth: Option<OauthBlock>,
}

#[derive(Deserialize)]
struct OauthBlock {
    #[serde(rename = "accessToken")]
    access_token: String,
}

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

fn credentials_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".claude").join(".credentials.json"))
}

pub async fn fetch() -> ProviderAccount {
    let path = match credentials_path() {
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
                "~/.claude/.credentials.json 없음 — 터미널에서 `claude auth login` 필요".into(),
            )
        }
    };

    let creds: Credentials = match serde_json::from_str(&raw) {
        Ok(c) => c,
        Err(e) => return ProviderAccount::error(PROVIDER, PRODUCT, format!("자격 파일 파싱 실패: {e}")),
    };

    let token = match creds.claude_ai_oauth {
        Some(block) => block.access_token,
        None => return ProviderAccount::auth_required(PROVIDER, PRODUCT, "OAuth 토큰 없음".into()),
    };

    let client = reqwest::Client::new();
    let resp = client
        .get("https://api.anthropic.com/api/oauth/usage")
        .bearer_auth(&token)
        .header("anthropic-beta", "oauth-2025-04-20")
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
