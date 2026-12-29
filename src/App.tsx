import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import "./App.css";
import type { ProviderAccount, SyncConfig, SyncStatus, UsageSnapshot } from "./types";

const GITHUB_PAT_NEW_URL =
  "https://github.com/settings/tokens/new?scopes=gist&description=AI+Usage+Gauge";

function normalizeGistId(raw: string): string {
  const trimmed = raw.trim().replace(/[?#].*$/, "").replace(/\/+$/, "");
  if (!trimmed) return "";
  const parts = trimmed.split("/");
  return parts[parts.length - 1] ?? "";
}

const STALE_AFTER_MS = 15 * 60 * 1000; // 15분

const PROVIDER_META: Record<string, { label: string; accent: string }> = {
  anthropic: { label: "Claude", accent: "#c96442" },
  openai: { label: "ChatGPT", accent: "#10a37f" },
  google: { label: "Antigravity", accent: "#4285f4" },
};

function usePulse() {
  const [, setTick] = useState(0);
  useEffect(() => {
    const id = setInterval(() => setTick((t) => t + 1), 1000);
    return () => clearInterval(id);
  }, []);
}

function formatCountdown(resetsAt: string | null): string {
  if (!resetsAt) return "—";
  const diffMs = new Date(resetsAt).getTime() - Date.now();
  if (diffMs <= 0) return "리셋됨";
  const totalMinutes = Math.floor(diffMs / 60000);
  const days = Math.floor(totalMinutes / 1440);
  const hours = Math.floor((totalMinutes % 1440) / 60);
  const minutes = totalMinutes % 60;
  if (days > 0) return `${days}일 ${hours}시간 후 리셋`;
  if (hours > 0) return `${hours}시간 ${minutes}분 후 리셋`;
  return `${minutes}분 후 리셋`;
}

function severityColor(percent: number): string {
  if (percent >= 90) return "#e5484d";
  if (percent >= 70) return "#f5a623";
  return "#3dd68c";
}

function ProviderCard({ account }: { account: ProviderAccount }) {
  const meta = PROVIDER_META[account.provider] ?? { label: account.product, accent: "#888" };
  const sortedWindows = useMemo(
    () => [...account.windows].sort((a, b) => b.used_percent - a.used_percent),
    [account.windows],
  );
  const primary = sortedWindows[0];
  const rest = sortedWindows.slice(1);

  return (
    <div className="card" style={{ borderColor: meta.accent }}>
      <div className="card-header">
        <span className="dot" style={{ background: meta.accent }} />
        <span className="card-title">{meta.label}</span>
        {account.status !== "ok" && <span className="badge badge-warn">{account.status}</span>}
      </div>

      {account.status === "auth_required" && (
        <p className="card-message">{account.error ?? "로그인이 필요합니다"}</p>
      )}
      {account.status === "error" && (
        <p className="card-message">일시적 오류: {account.error ?? "알 수 없는 오류"}</p>
      )}

      {account.status === "ok" && primary && (
        <>
          <div className="window-row window-primary">
            <div className="window-label">
              <span>{primary.label}</span>
              <span>{primary.used_percent.toFixed(0)}%</span>
            </div>
            <div className="progress-track">
              <div
                className="progress-fill"
                style={{
                  width: `${Math.min(100, primary.used_percent)}%`,
                  background: severityColor(primary.used_percent),
                }}
              />
            </div>
            <div className="window-reset">{formatCountdown(primary.resets_at)}</div>
          </div>

          {rest.map((w) => (
            <div className="window-row window-secondary" key={w.id}>
              <div className="window-label">
                <span>{w.label}</span>
                <span>{w.used_percent.toFixed(0)}%</span>
              </div>
              <div className="progress-track progress-track-sm">
                <div
                  className="progress-fill"
                  style={{
                    width: `${Math.min(100, w.used_percent)}%`,
                    background: severityColor(w.used_percent),
                  }}
                />
              </div>
            </div>
          ))}
        </>
      )}

      {account.status === "ok" && !primary && (
        <p className="card-message">표시할 사용량 데이터가 없습니다</p>
      )}
    </div>
  );
}

function formatSyncStatus(status: SyncStatus | null): string {
  if (!status) return "아직 업로드한 적 없음";
  const time = new Date(status.at).toLocaleTimeString("ko-KR");
  return status.ok ? `${time} 업로드 성공` : `${time} 업로드 실패 (${status.detail})`;
}

function SyncSettings({ onClose }: { onClose: () => void }) {
  const [gistId, setGistId] = useState("");
  const [pat, setPat] = useState("");
  const [enabled, setEnabled] = useState(false);
  const [hasToken, setHasToken] = useState(false);
  const [saving, setSaving] = useState(false);
  const [lastSync, setLastSync] = useState<SyncStatus | null>(null);

  useEffect(() => {
    invoke<SyncConfig>("get_sync_config").then((cfg) => {
      setGistId(cfg.gist_id);
      setEnabled(cfg.enabled);
    });
    invoke<boolean>("has_sync_token").then(setHasToken);
    invoke<SyncStatus | null>("get_last_sync_status").then(setLastSync);

    const unlisten = listen<SyncStatus>("usage://sync_status", (event) => {
      setLastSync(event.payload);
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  async function handleSave() {
    const cleanGistId = normalizeGistId(gistId);
    const cleanPat = pat.trim();
    setSaving(true);
    try {
      const status = await invoke<SyncStatus | null>("set_sync_config", {
        gistId: cleanGistId,
        pat: cleanPat ? cleanPat : null,
        enabled,
      });
      setGistId(cleanGistId);
      if (cleanPat) {
        setHasToken(true);
        setPat("");
      }
      setLastSync(status);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="sync-settings">
      <div className="sync-settings-header">
        <span>iPhone 연동 (GitHub Gist)</span>
        <button className="refresh-btn" onClick={onClose}>
          ✕
        </button>
      </div>
      <label className="sync-field">
        <span>Gist ID</span>
        <input
          type="text"
          placeholder="Secret Gist ID 또는 URL 붙여넣기"
          value={gistId}
          onChange={(e) => setGistId(e.target.value)}
        />
      </label>
      <label className="sync-field">
        <span>GitHub PAT {hasToken && <em className="sync-ok">(등록됨)</em>}</span>
        <input
          type="password"
          placeholder={hasToken ? "변경 시에만 입력" : "ghp_... (gist 권한만)"}
          value={pat}
          onChange={(e) => setPat(e.target.value)}
        />
      </label>
      <p className="sync-help">
        Classic PAT에서 <code>gist</code> 권한만 체크해 발급하세요.{" "}
        <button type="button" className="sync-link-btn" onClick={() => openUrl(GITHUB_PAT_NEW_URL)}>
          토큰 발급 ↗
        </button>
      </p>
      <label className="sync-field sync-field-row">
        <input type="checkbox" checked={enabled} onChange={(e) => setEnabled(e.target.checked)} />
        <span>5분마다 iPhone용 집계 수치 업로드</span>
      </label>
      <p className={`sync-status ${lastSync?.ok === false ? "sync-status-error" : ""}`}>
        마지막 업로드: {formatSyncStatus(lastSync)}
      </p>
      <button className="sync-save-btn" onClick={handleSave} disabled={saving}>
        {saving ? "저장 중…" : "저장"}
      </button>
    </div>
  );
}

function App() {
  const [snapshot, setSnapshot] = useState<UsageSnapshot | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [showSyncSettings, setShowSyncSettings] = useState(false);
  usePulse();

  useEffect(() => {
    invoke<UsageSnapshot | null>("get_cached_snapshot").then((s) => {
      if (s) setSnapshot(s);
    });

    const unlisten = listen<UsageSnapshot>("usage://snapshot", (event) => {
      setSnapshot(event.payload);
      setRefreshing(false);
    });

    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  const isStale = snapshot
    ? Date.now() - new Date(snapshot.collected_at).getTime() > STALE_AFTER_MS
    : false;

  async function handleRefresh() {
    setRefreshing(true);
    try {
      const s = await invoke<UsageSnapshot>("refresh_now");
      setSnapshot(s);
    } finally {
      setRefreshing(false);
    }
  }

  return (
    <div className="widget">
      <div className="titlebar" data-tauri-drag-region>
        <span className="titlebar-text" data-tauri-drag-region>
          AI Usage Gauge
        </span>
        <button className="refresh-btn" onClick={() => setShowSyncSettings(true)} title="iPhone 연동 설정">
          ⚙
        </button>
        <button className="refresh-btn" onClick={handleRefresh} disabled={refreshing}>
          {refreshing ? "⟳" : "↻"}
        </button>
      </div>

      {showSyncSettings && <SyncSettings onClose={() => setShowSyncSettings(false)} />}

      <div className="cards">
        {snapshot ? (
          snapshot.accounts.map((account) => <ProviderCard key={account.provider} account={account} />)
        ) : (
          <p className="card-message loading">수집 중…</p>
        )}
      </div>

      <div className="footer">
        {snapshot && (
          <span className={isStale ? "stale" : ""}>
            마지막 갱신: {new Date(snapshot.collected_at).toLocaleTimeString("ko-KR")}
            {isStale && " · PC 오프라인 가능성"}
          </span>
        )}
      </div>
    </div>
  );
}

export default App;
