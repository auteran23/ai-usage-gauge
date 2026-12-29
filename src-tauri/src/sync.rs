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

pub async fn push_if_enabled(snapshot: &UsageSnapshot) {
    let cfg = load_config();
    let gist_id = cfg.gist_id.trim();
    if !cfg.enabled || gist_id.is_empty() {
        return;
    }
    let Some(token) = get_write_token() else {
        return;
    };
    let Ok(snapshot_json) = serde_json::to_string(snapshot) else {
        return;
    };

    let mut files = HashMap::new();
    files.insert(GIST_FILE, GistFile { content: &snapshot_json });
    let body = GistPatch { files };

    let url = format!("https://api.github.com/gists/{gist_id}");
    let client = reqwest::Client::new();
    let _ = client
        .patch(url)
        .bearer_auth(token)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(reqwest::header::USER_AGENT, "ai-usage-gauge")
        .json(&body)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await;
    // Gist 업로드 실패는 치명적이지 않으므로(다음 5분 폴링에서 재시도) 조용히 무시한다.
}
