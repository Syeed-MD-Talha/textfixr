// TypeScript mirrors of the Rust types. Settings use snake_case (serde default).
export type Mode = "Manual" | "Auto";
export type EngineMode = "Quick" | "Llm" | "Both";
export type Sensitivity = "MajorOnly" | "All";
export type ProfileKind = "Cloud" | "Local" | "Embedded";

export interface ModelProfile {
  id: string;
  name: string;
  base_url: string;
  model: string;
  kind: ProfileKind;
  json_mode: boolean;
  temperature: number;
  timeout_secs: number;
  extra_headers: [string, string][];
}

export interface Settings {
  version: number;
  mode: Mode;
  engine_mode: EngineMode;
  paused: boolean;
  hotkey: string;
  show_fix_button: boolean;
  fix_button_timeout_ms: number;
  alternatives_count: number;
  sensitivity: Sensitivity;
  max_chars: number;
  active_profile_id: string | null;
  profiles: ModelProfile[];
  auto_idle_delay_ms: number;
  auto_min_words: number;
  auto_show_looks_good: boolean;
  copy_timeout_ms: number;
  paste_delay_ms: number;
  excluded_apps: string[];
  autostart: boolean;
  privacy_notice_accepted: boolean;
}

export interface SettingsView {
  settings: Settings;
  /** profile id -> masked key hint, or null when no key is stored */
  keys: Record<string, string | null>;
}

export interface TestResult {
  ok: boolean;
  latency_ms: number;
  message: string;
}

export type Severity = "none" | "minor" | "major";

export interface CheckResult {
  has_error: boolean;
  severity: Severity;
  corrected: string;
  alternatives: string[];
}

export type PopupState =
  | { kind: "loading"; sessionId: string; original: string }
  | { kind: "result"; sessionId: string; original: string; result: CheckResult; model: string; refining: boolean; note: string | null }
  | { kind: "error"; sessionId: string; original: string; message: string; canRetry: boolean };

export interface ToastPayload {
  text: string;
  variant: "ok" | "issue" | "info" | "error";
  clickable: boolean;
}
