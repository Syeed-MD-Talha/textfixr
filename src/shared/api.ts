import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { PopupState, Settings, SettingsView, TestResult, ToastPayload } from "./types";

export const api = {
  getSettings: () => invoke<SettingsView>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  setApiKey: (profileId: string, key: string) => invoke<void>("set_api_key", { profileId, key }),
  deleteApiKey: (profileId: string) => invoke<void>("delete_api_key", { profileId }),
  testProfile: (profileId: string) => invoke<TestResult>("test_profile", { profileId }),
  listModels: (baseUrl: string, profileId?: string) =>
    invoke<string[]>("list_local_models", { baseUrl, profileId: profileId ?? null }),
  popupReady: () => invoke<PopupState | null>("popup_ready"),
  popupResize: (height: number) => invoke<void>("popup_resize", { height }),
  applyChoice: (sessionId: string, text: string) => invoke<void>("apply_choice", { sessionId, text }),
  copyChoice: (text: string) => invoke<void>("copy_choice", { text }),
  dismissPopup: () => invoke<void>("dismiss_popup"),
  retryCheck: (sessionId: string) => invoke<void>("retry_check", { sessionId }),
  fixButtonClicked: () => invoke<void>("fix_button_clicked"),
  dismissFixButton: () => invoke<void>("dismiss_fix_button"),
  fixButtonHover: (on: boolean) => invoke<void>("fix_button_hover", { on }),
  fixButtonDrag: (phase: "begin" | "move" | "end") => invoke<void>("fix_button_drag", { phase }),
  localModelStatus: () => invoke<LocalModelStatus>("local_model_status"),
  downloadLocalModel: () => invoke<void>("download_local_model"),
  cancelLocalDownload: () => invoke<void>("cancel_local_download"),
  deleteLocalModel: () => invoke<void>("delete_local_model"),
  toastClicked: () => invoke<void>("toast_clicked"),
  openSettings: () => invoke<void>("open_settings"),
  clearCache: () => invoke<void>("clear_cache"),
  appInfo: () => invoke<{ version: string }>("get_app_info"),
  pickCurrentApp: () => invoke<string>("pick_current_app"),
};

export interface LocalModelStatus { installed: boolean; downloading: boolean; sizeMb: number }
export const onModelProgress = (cb: (p: { downloaded: number; total: number }) => void): Promise<UnlistenFn> =>
  listen<{ downloaded: number; total: number }>("model://progress", (e) => cb(e.payload));

export const onPopupState = (cb: (s: PopupState) => void): Promise<UnlistenFn> =>
  listen<PopupState>("popup://state", (e) => cb(e.payload));
export const onToast = (cb: (t: ToastPayload) => void): Promise<UnlistenFn> =>
  listen<ToastPayload>("toast://show", (e) => cb(e.payload));
export const onSettingsChanged = (cb: () => void): Promise<UnlistenFn> =>
  listen("settings://changed", () => cb());

export const errText = (e: unknown): string =>
  typeof e === "string" ? e : (e as Error)?.message ?? String(e);
