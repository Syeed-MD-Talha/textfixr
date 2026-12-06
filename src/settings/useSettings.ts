import { useCallback, useEffect, useState } from "react";
import { api, errText, onSettingsChanged } from "../shared/api";
import type { Settings, SettingsView } from "../shared/types";

export function useSettings() {
  const [view, setView] = useState<SettingsView | null>(null);
  const [error, setError] = useState<string | null>(null);

  // The webview can load before the backend has registered its state: retry briefly.
  const reload = useCallback(async () => {
    for (let i = 0; i < 40; i++) {
      try {
        setView(await api.getSettings());
        return;
      } catch (e) {
        if (i === 39) setError(errText(e));
        await new Promise((r) => setTimeout(r, 250));
      }
    }
  }, []);

  useEffect(() => {
    reload();
    const un = onSettingsChanged(reload);
    return () => {
      un.then((f) => f());
    };
  }, [reload]);

  /** Apply a patch live; the backend re-registers hotkeys, hooks, tray, etc. */
  const save = useCallback(
    async (patch: Partial<Settings>) => {
      if (!view) return false;
      setError(null);
      const next = { ...view.settings, ...patch };
      setView({ ...view, settings: next });
      let ok = true;
      try {
        await api.saveSettings(next);
      } catch (e) {
        ok = false;
        setError(errText(e));
      }
      await reload();
      return ok;
    },
    [view, reload]
  );

  return { view, save, error, clearError: () => setError(null), reload };
}

export type SettingsCtx = ReturnType<typeof useSettings>;
