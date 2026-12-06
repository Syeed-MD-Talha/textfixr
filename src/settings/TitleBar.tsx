import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Logo } from "../shared/Logo";

/** Branded title bar replacing the plain Windows one: drag to move, double-click to maximise. */
export function TitleBar({ subtitle }: { subtitle?: string }) {
  const win = getCurrentWindow();
  const [maxed, setMaxed] = useState(false);

  useEffect(() => {
    const sync = () => win.isMaximized().then(setMaxed).catch(() => {});
    sync();
    const un = win.onResized(sync);
    return () => {
      un.then((f) => f());
    };
  }, [win]);

  return (
    <div className="titlebar" data-tauri-drag-region>
      <div className="tb-brand" data-tauri-drag-region>
        <Logo size={18} />
        <span className="tb-name" data-tauri-drag-region>TextFixr</span>
        {subtitle && <span className="tb-sub" data-tauri-drag-region>{subtitle}</span>}
      </div>
      <div className="tb-actions">
        <button className="tb-btn" title="Minimise" aria-label="Minimise" onClick={() => win.minimize()}>
          <svg viewBox="0 0 10 10"><path d="M1 5.5h8" /></svg>
        </button>
        <button className="tb-btn" title={maxed ? "Restore" : "Maximise"} aria-label={maxed ? "Restore" : "Maximise"} onClick={() => win.toggleMaximize()}>
          {maxed ? (
            <svg viewBox="0 0 10 10"><path d="M3 1.5h5.5V7M1.5 3h5.5v5.5H1.5z" /></svg>
          ) : (
            <svg viewBox="0 0 10 10"><rect x="1.5" y="1.5" width="7" height="7" rx="1" /></svg>
          )}
        </button>
        <button className="tb-btn close" title="Close" aria-label="Close" onClick={() => win.close()}>
          <svg viewBox="0 0 10 10"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7" /></svg>
        </button>
      </div>
    </div>
  );
}
