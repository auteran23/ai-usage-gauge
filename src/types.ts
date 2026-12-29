export interface UsageWindow {
  id: string;
  label: string;
  used_percent: number;
  resets_at: string | null;
}

export interface ProviderAccount {
  provider: "anthropic" | "openai" | "google" | string;
  product: string;
  status: "ok" | "auth_required" | "error" | string;
  confidence: "server_reported" | "unknown" | string;
  browser_usage_included: boolean | null;
  windows: UsageWindow[];
  error: string | null;
}

export interface UsageSnapshot {
  schema_version: number;
  collected_at: string;
  accounts: ProviderAccount[];
}

export interface SyncConfig {
  gist_id: string;
  enabled: boolean;
}

export interface SyncStatus {
  ok: boolean;
  at: string;
  detail: string;
}
