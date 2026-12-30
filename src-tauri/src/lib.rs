mod adapters;
mod snapshot;
mod sync;
mod tokenfile;

use snapshot::UsageSnapshot;
use std::sync::Mutex;
use sync::SyncStatus;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, State,
};

const POLL_INTERVAL_SECS: u64 = 300; // 5분 기본 폴링

struct AppState {
    latest: Mutex<Option<UsageSnapshot>>,
    last_sync: Mutex<Option<SyncStatus>>,
}

async fn collect_snapshot() -> UsageSnapshot {
    let (claude, codex, agy) = tokio::join!(
        adapters::claude::fetch(),
        adapters::codex::fetch(),
        adapters::agy::fetch(),
    );

    UsageSnapshot {
        schema_version: 1,
        collected_at: chrono::Utc::now().to_rfc3339(),
        accounts: vec![claude, codex, agy],
    }
}

fn record_sync_status(app: &tauri::AppHandle, status: Option<SyncStatus>) {
    let Some(status) = status else { return };
    let state = app.state::<AppState>();
    *state.last_sync.lock().unwrap() = Some(status.clone());
    let _ = app.emit("usage://sync_status", &status);
}

async fn refresh_and_broadcast(app: &tauri::AppHandle) {
    let snapshot = collect_snapshot().await;
    {
        let state = app.state::<AppState>();
        *state.latest.lock().unwrap() = Some(snapshot.clone());
    }
    let _ = app.emit("usage://snapshot", &snapshot);
    let status = sync::push_if_enabled(&snapshot).await;
    record_sync_status(app, status);
}

#[tauri::command]
fn get_cached_snapshot(state: State<AppState>) -> Option<UsageSnapshot> {
    state.latest.lock().unwrap().clone()
}

#[tauri::command]
async fn refresh_now(app: tauri::AppHandle) -> Result<UsageSnapshot, String> {
    let snapshot = collect_snapshot().await;
    {
        let state = app.state::<AppState>();
        *state.latest.lock().unwrap() = Some(snapshot.clone());
    }
    let _ = app.emit("usage://snapshot", &snapshot);
    let status = sync::push_if_enabled(&snapshot).await;
    record_sync_status(&app, status);
    Ok(snapshot)
}

#[tauri::command]
fn get_sync_config() -> sync::SyncConfig {
    sync::load_config()
}

#[tauri::command]
fn get_last_sync_status(state: State<AppState>) -> Option<SyncStatus> {
    state.last_sync.lock().unwrap().clone()
}

#[tauri::command]
async fn set_sync_config(
    app: tauri::AppHandle,
    gist_id: String,
    pat: Option<String>,
    enabled: bool,
) -> Result<Option<SyncStatus>, String> {
    if let Some(token) = pat {
        let token = token.trim();
        if !token.is_empty() {
            sync::set_write_token(token).map_err(|e| e.to_string())?;
        }
    }
    sync::save_config(&sync::SyncConfig {
        gist_id: gist_id.trim().to_string(),
        enabled,
    })
    .map_err(|e| e.to_string())?;

    // 설정 저장 직후, 다음 5분 폴링을 기다리지 않고 현재 캐시된 스냅샷을 바로 1회 업로드해
    // 사용자가 저장 버튼을 누르자마자 연동 성공 여부를 확인할 수 있게 한다.
    let cached = app.state::<AppState>().latest.lock().unwrap().clone();
    let status = match cached {
        Some(snapshot) => sync::push_if_enabled(&snapshot).await,
        None => None,
    };
    record_sync_status(&app, status.clone());
    Ok(status)
}

#[tauri::command]
fn has_sync_token() -> bool {
    sync::has_write_token()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            latest: Mutex::new(None),
            last_sync: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_cached_snapshot,
            refresh_now,
            get_sync_config,
            get_last_sync_status,
            set_sync_config,
            has_sync_token
        ])
        .setup(|app| {
            let refresh_item = MenuItem::with_id(app, "refresh", "새로고침", true, None::<&str>)?;
            let toggle_item = MenuItem::with_id(app, "toggle_top", "항상 위 켜기/끄기", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&refresh_item, &toggle_item, &quit_item])?;

            let icon = app
                .default_window_icon()
                .expect("번들 아이콘이 설정되어 있어야 합니다")
                .clone();

            TrayIconBuilder::new()
                .icon(icon)
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "refresh" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            refresh_and_broadcast(&app).await;
                        });
                    }
                    "toggle_top" => {
                        if let Some(window) = app.get_webview_window("main") {
                            if let Ok(is_top) = window.is_always_on_top() {
                                let _ = window.set_always_on_top(!is_top);
                            }
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    refresh_and_broadcast(&app_handle).await;
                    tokio::time::sleep(std::time::Duration::from_secs(POLL_INTERVAL_SECS)).await;
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
