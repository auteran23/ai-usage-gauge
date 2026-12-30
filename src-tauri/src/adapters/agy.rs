use crate::snapshot::{ProviderAccount, UsageWindow};
use serde::Deserialize;
use std::path::PathBuf;
use tokio::process::Command;

const PROVIDER: &str = "google";
const PRODUCT: &str = "Antigravity (Gemini)";

#[derive(Deserialize)]
struct AgyUsageResponse {
    status: String,
    command: Option<AgyCommand>,
}

#[derive(Deserialize)]
struct AgyCommand {
    data: AgyUsageData,
}

#[derive(Deserialize)]
struct AgyUsageData {
    groups: Vec<AgyGroup>,
}

#[derive(Deserialize)]
struct AgyGroup {
    name: String,
    buckets: Vec<AgyBucket>,
}

#[derive(Deserialize)]
struct AgyBucket {
    id: String,
    name: String,
    remaining_fraction: f64,
    reset_time: Option<String>,
}

fn which_on_path(bin: &str) -> bool {
    let exe_name = if cfg!(windows) {
        format!("{bin}.exe")
    } else {
        bin.to_string()
    };
    std::env::var_os("PATH")
        .map(|path_var| {
            std::env::split_paths(&path_var).any(|dir| dir.join(&exe_name).exists())
        })
        .unwrap_or(false)
}

fn resolve_agy_binary() -> PathBuf {
    if which_on_path("agy") {
        return PathBuf::from("agy");
    }
    if let Some(home) = dirs::home_dir() {
        let mut candidates = vec![home.join(".local").join("agy").join("bin").join(if cfg!(windows) {
            "agy.exe"
        } else {
            "agy"
        })];
        // macOS GUI 앱(.app)은 터미널 PATH를 상속받지 못하는 경우가 많아 흔한 설치 경로를 추가로 탐색한다.
        if cfg!(target_os = "macos") {
            candidates.push(home.join(".local").join("bin").join("agy"));
        }
        for candidate in candidates {
            if candidate.exists() {
                return candidate;
            }
        }
    }
    if cfg!(target_os = "macos") {
        for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
            let candidate = PathBuf::from(dir).join("agy");
            if candidate.exists() {
                return candidate;
            }
        }
    }
    PathBuf::from("agy")
}

pub async fn fetch() -> ProviderAccount {
    let binary = resolve_agy_binary();
    let output = Command::new(&binary).args(["usage", "--json"]).output().await;

    let output = match output {
        Ok(o) => o,
        Err(e) => {
            return ProviderAccount::auth_required(
                PROVIDER,
                PRODUCT,
                format!("agy 실행 실패({e}) — 설치 경로를 확인하거나 `agy login`을 실행하세요"),
            )
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        return ProviderAccount::error(PROVIDER, PRODUCT, if stderr.is_empty() { stdout } else { stderr });
    }

    let parsed: AgyUsageResponse = match serde_json::from_str(&stdout) {
        Ok(p) => p,
        Err(e) => return ProviderAccount::error(PROVIDER, PRODUCT, format!("agy 응답 파싱 실패: {e}")),
    };

    if parsed.status != "SUCCESS" {
        return ProviderAccount::error(PROVIDER, PRODUCT, format!("agy status={}", parsed.status));
    }

    let mut windows = Vec::new();
    if let Some(command) = parsed.command {
        for group in command.data.groups {
            for bucket in group.buckets {
                windows.push(UsageWindow {
                    id: bucket.id,
                    label: format!("{} · {}", group.name, bucket.name),
                    used_percent: (((1.0 - bucket.remaining_fraction) * 100.0) * 100.0).round() / 100.0,
                    resets_at: bucket.reset_time.filter(|s| !s.is_empty()),
                });
            }
        }
    }

    ProviderAccount {
        provider: PROVIDER.into(),
        product: PRODUCT.into(),
        status: "ok".into(),
        confidence: "server_reported".into(),
        browser_usage_included: None,
        windows,
        error: None,
    }
}
