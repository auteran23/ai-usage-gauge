import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ProviderAccount, UsageSnapshot } from "./types";

const STALE_AFTER_MS = 15 * 60 * 1000; // 15분
const CACHE_KEY = "ai-usage-gauge:last-snapshot";
const CONFIG_KEY = "ai-usage-gauge:config";
const GIST_FILENAME = "usage-snapshot.json";

const PROVIDER_META: Record<string, { label: string; accent: string }> = {
  anthropic: { label: "Claude", accent: "#c96442" },
  openai: { label: "Codex", accent: "#10a37f" },
  google: { label: "Gemini", accent: "#4285f4" },
};

interface GistConfig {
  gistId: string;
  pat: string;
}

interface GistApiResponse {
  files?: Record<string, { content?: string; truncated?: boolean }>;
}

function normalizeGistId(raw: string): string {
  const trimmed = raw.trim().replace(/[?#].*$/, "").replace(/\/+$/, "");
  if (!trimmed) return "";
  const parts = trimmed.split("/");
  return parts[parts.length - 1] ?? "";
}

function loadConfig(): GistConfig | null {
  try {
    const raw = localStorage.getItem(CONFIG_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (typeof parsed.gistId === "string" && typeof parsed.pat === "string") return parsed;
    return null;
  } catch {
    return null;
  }
}

function saveConfig(config: GistConfig) {
  localStorage.setItem(CONFIG_KEY, JSON.stringify(config));
}

function loadCachedSnapshot(): UsageSnapshot | null {
  try {
    const raw = localStorage.getItem(CACHE_KEY);
    return raw ? (JSON.parse(raw) as UsageSnapshot) : null;
  } catch {
    return null;
  }
}

function formatCountdown(resetsAt: string | null): string {
  if (!resetsAt) return "—";
  const diffMs = new Date(resetsAt).getTime() - Date.now();
  if (Number.isNaN(diffMs)) return "—";
  if (diffMs <= 0) return "리셋됨";
  const totalMinutes = Math.floor(diffMs / 60000);
  const days = Math.floor(totalMinutes / 1440);
  const hours = Math.floor((totalMinutes % 1440) / 60);
  const minutes = totalMinutes % 60;
  if (days > 0) return `${days}일 ${hours}시간 후`;
  if (hours > 0) return `${hours}시간 ${minutes}분 후`;
  return `${minutes}분 후`;
}

function severityColor(percent: number): string {
  if (percent >= 85) return "#e5484d";
  if (percent >= 60) return "#f5a623";
  return "#3dd68c";
}

function usePulse() {
  const [, setTick] = useState(0);
  useEffect(() => {
    const id = setInterval(() => setTick((t) => t + 1), 1000);
    return () => clearInterval(id);
  }, []);
}

function useSnapshot(config: GistConfig | null) {
  const [snapshot, setSnapshot] = useState<UsageSnapshot | null>(() => loadCachedSnapshot());
  const [refreshing, setRefreshing] = useState(false);
  const [fetchError, setFetchError] = useState<string | null>(null);
  const etagRef = useRef<string | null>(null);

  useEffect(() => {
    etagRef.current = null;
  }, [config]);

  const refresh = useCallback(async () => {
    if (!config) return;
    setRefreshing(true);
    setFetchError(null);
    try {
      const headers: Record<string, string> = {
        Accept: "application/vnd.github+json",
        Authorization: `Bearer ${config.pat}`,
      };
      if (etagRef.current) headers["If-None-Match"] = etagRef.current;

      const res = await fetch(`https://api.github.com/gists/${encodeURIComponent(config.gistId)}`, {
        headers,
        cache: "no-store",
      });

      if (res.status === 304) return; // 변경 없음 — Rate Limit 미차감

      if (!res.ok) {
        if (res.status === 401) setFetchError("인증 실패 (GitHub PAT 확인)");
        else if (res.status === 403) setFetchError("접근 거부 또는 API 한도 초과");
        else if (res.status === 404) setFetchError("Gist를 찾을 수 없음 (Gist ID·PAT 권한 확인)");
        else setFetchError(`GitHub API 오류 (HTTP ${res.status})`);
        return;
      }

      const gist = (await res.json()) as GistApiResponse;
      const file = gist.files?.[GIST_FILENAME];
      if (!file || typeof file.content !== "string") {
        setFetchError(`Gist에 ${GIST_FILENAME} 파일이 없습니다`);
        return;
      }

      const data = JSON.parse(file.content) as UsageSnapshot;
      const nextEtag = res.headers.get("ETag");
      if (nextEtag) etagRef.current = nextEtag;

      setSnapshot(data);
      localStorage.setItem(CACHE_KEY, JSON.stringify(data));
    } catch {
      setFetchError("네트워크 오류");
    } finally {
      setRefreshing(false);
    }
  }, [config]);

  useEffect(() => {
    if (!config) return;
    refresh();

    const onVisible = () => {
      if (document.visibilityState === "visible") refresh();
    };
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("focus", refresh);

    return () => {
      document.removeEventListener("visibilitychange", onVisible);
      window.removeEventListener("focus", refresh);
    };
  }, [config, refresh]);

  return { snapshot, refreshing, fetchError, refresh };
}

// standalone(홈화면 추가) 모드에서는 네이티브 pull-to-refresh가 동작하지 않으므로
// 화면 최상단에서 아래로 당기는 제스처를 감지해 가볍게 흉내낸다.
function usePullToRefresh(onRefresh: () => void) {
  const startY = useRef<number | null>(null);
  const [pulling, setPulling] = useState(false);

  useEffect(() => {
    const onTouchStart = (e: TouchEvent) => {
      if (window.scrollY === 0) startY.current = e.touches[0].clientY;
    };
    const onTouchMove = (e: TouchEvent) => {
      if (startY.current === null) return;
      const delta = e.touches[0].clientY - startY.current;
      setPulling(delta > 60);
    };
    const onTouchEnd = () => {
      if (pulling) onRefresh();
      setPulling(false);
      startY.current = null;
    };

    window.addEventListener("touchstart", onTouchStart, { passive: true });
    window.addEventListener("touchmove", onTouchMove, { passive: true });
    window.addEventListener("touchend", onTouchEnd);
    return () => {
      window.removeEventListener("touchstart", onTouchStart);
      window.removeEventListener("touchmove", onTouchMove);
      window.removeEventListener("touchend", onTouchEnd);
    };
  }, [pulling, onRefresh]);

  return pulling;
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

      {account.status === "auth_required" && <p className="card-message">로그인이 필요합니다</p>}
      {account.status === "error" && <p className="card-message">일시적 오류</p>}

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

      {account.status === "ok" && !primary && <p className="card-message">표시할 사용량 데이터가 없습니다</p>}
    </div>
  );
}

function SetupScreen({
  initialGistId = "",
  onSave,
  onCancel,
}: {
  initialGistId?: string;
  onSave: (config: GistConfig) => void;
  onCancel?: () => void;
}) {
  const [gistId, setGistId] = useState(initialGistId);
  const [pat, setPat] = useState("");

  const cleanGistId = normalizeGistId(gistId);
  const cleanPat = pat.trim();

  return (
    <div className="setup">
      <h1>AI Usage Gauge 설정</h1>
      <p className="setup-help">
        Windows 위젯에 등록한 Secret Gist ID와 GitHub PAT(<code>gist</code> 권한)을 입력하세요. 이
        값은 이 기기의 브라우저에만 저장되고 서버로 전송되지 않습니다.
      </p>
      <label>
        Gist ID
        <input
          value={gistId}
          onChange={(e) => setGistId(e.target.value)}
          placeholder="Secret Gist ID 또는 URL"
          autoCapitalize="none"
          autoCorrect="off"
        />
      </label>
      <label>
        GitHub PAT
        <input
          value={pat}
          onChange={(e) => setPat(e.target.value)}
          type="password"
          placeholder="ghp_... (gist 권한만)"
          autoCapitalize="none"
          autoCorrect="off"
        />
      </label>
      <button
        className="setup-submit"
        disabled={!cleanGistId || !cleanPat}
        onClick={() => onSave({ gistId: cleanGistId, pat: cleanPat })}
      >
        저장하고 시작
      </button>
      {onCancel && (
        <button type="button" className="setup-cancel" onClick={onCancel}>
          취소
        </button>
      )}
    </div>
  );
}

function App() {
  const [config, setConfig] = useState<GistConfig | null>(() => loadConfig());
  const [editing, setEditing] = useState(false);
  const { snapshot, refreshing, fetchError, refresh } = useSnapshot(config);
  const pulling = usePullToRefresh(refresh);
  usePulse();

  if (!config || editing) {
    return (
      <SetupScreen
        initialGistId={config?.gistId ?? ""}
        onSave={(c) => {
          saveConfig(c);
          setConfig(c);
          setEditing(false);
        }}
        onCancel={config ? () => setEditing(false) : undefined}
      />
    );
  }

  const isStale = snapshot ? Date.now() - new Date(snapshot.collected_at).getTime() > STALE_AFTER_MS : false;

  return (
    <div className="page">
      {pulling && <div className="pull-indicator">놓으면 새로고침</div>}

      <header className="topbar">
        <span className="topbar-title">AI Usage Gauge</span>
        <div className="topbar-actions">
          <button className="refresh-btn" onClick={() => setEditing(true)} aria-label="설정">
            ⚙
          </button>
          <button className="refresh-btn" onClick={refresh} disabled={refreshing} aria-label="새로고침">
            {refreshing ? "⟳" : "↻"}
          </button>
        </div>
      </header>

      {isStale && (
        <div className="stale-banner">⚠ {Math.floor((Date.now() - new Date(snapshot!.collected_at).getTime()) / 60000)}분 전 수집됨 — Windows 위젯이 꺼져 있을 수 있습니다</div>
      )}
      {fetchError && <div className="error-banner">{fetchError}</div>}

      <main className="cards">
        {snapshot ? (
          snapshot.accounts.map((account) => <ProviderCard key={account.provider} account={account} />)
        ) : (
          <p className="card-message loading">불러오는 중…</p>
        )}
      </main>

      <footer className="footer">
        {snapshot && (
          <span>마지막 갱신: {new Date(snapshot.collected_at).toLocaleString("ko-KR")}</span>
        )}
      </footer>
    </div>
  );
}

export default App;
