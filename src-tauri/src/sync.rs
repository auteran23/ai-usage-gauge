// Zero-Secret Sync 업로더: 집계된 UsageSnapshot(JSON)만 GitHub Secret Gist에 PATCH한다.
// GitHub PAT(gist 권한)는 디스크 평문 파일이 아닌 Windows Credential Manager(keyring)에 저장한다.
use crate::snapshot::UsageSnapshot;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

const SERVICE: &str = "ai-usage-gauge";
const TOKEN_KEY: &str = "cloud_write_token";
const GIST_FILE: &str = "usage-snapshot.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SyncConfig {
    pub gist_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatus {
    pub ok: bool,
    pub at: String,
    pub detail: String,
}

fn config_path() -> PathBuf {
    let mut dir = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
    dir.push("ai-usage-gauge");
    let _ = fs::create_dir_all(&dir);
    dir.push("sync_config.json");
    dir
}

pub fn load_config() -> SyncConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &SyncConfig) -> anyhow::Result<()> {
    fs::write(config_path(), serde_json::to_string_pretty(cfg)?)?;
    Ok(())
}

pub fn set_write_token(token: &str) -> anyhow::Result<()> {
    keyring::Entry::new(SERVICE, TOKEN_KEY)?.set_password(token)?;
    Ok(())
}

pub fn has_write_token() -> bool {
    get_write_token().is_some()
}

fn get_write_token() -> Option<String> {
    keyring::Entry::new(SERVICE, TOKEN_KEY).ok()?.get_password().ok()
}

#[derive(Serialize)]
struct GistFile<'a> {
    content: &'a str,
}

#[derive(Serialize)]
struct GistPatch<'a> {
    files: HashMap<&'a str, GistFile<'a>>,
}

// 업로드를 시도하지 않은 경우(비활성화/Gist ID 또는 토큰 없음)는 None을 반환해
// "마지막 업로드 결과"로 표시하지 않는다. 실제로 시도한 경우에만 Some(SyncStatus).
pub async fn push_if_enabled(snapshot: &UsageSnapshot) -> Option<SyncStatus> {
    let cfg = load_config();
    let gist_id = cfg.gist_id.trim();
    if !cfg.enabled || gist_id.is_empty() {
        return None;
    }
    let token = get_write_token()?;
    let at = chrono::Utc::now().to_rfc3339();

    let Ok(snapshot_json) = serde_json::to_string(snapshot) else {
        return Some(SyncStatus {
            ok: false,
            at,
            detail: "스냅샷 직렬화 실패".to_string(),
        });
    };

    let mut files = HashMap::new();
    files.insert(GIST_FILE, GistFile { content: &snapshot_json });
    let body = GistPatch { files };

    let url = format!("https://api.github.com/gists/{gist_id}");
    let client = reqwest::Client::new();
    let result = client
        .patch(url)
        .bearer_auth(token)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(reqwest::header::USER_AGENT, "ai-usage-gauge")
        .json(&body)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await;

    // 응답 본문·토큰은 어떤 경우에도 로그·상태 메시지에 남기지 않는다(HTTP 상태 코드만 사용).
    Some(match result {
        Ok(resp) if resp.status().is_success() => SyncStatus {
            ok: true,
            at,
            detail: "성공".to_string(),
        },
        Ok(resp) => SyncStatus {
            ok: false,
            at,
            detail: format!("HTTP {}", resp.status().as_u16()),
        },
        Err(e) if e.is_timeout() => SyncStatus {
            ok: false,
            at,
            detail: "시간 초과".to_string(),
        },
        Err(_) => SyncStatus {
            ok: false,
            at,
            detail: "네트워크 오류".to_string(),
        },
    })
}
