import { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import "../shared/theme.css";
import { api, onToast } from "../shared/api";
import type { ToastPayload } from "../shared/types";

const css = `
  .toast { height: 40px; margin: 2px; padding: 0 14px 0 10px; display: inline-flex; align-items: center; gap: 8px; max-width: 336px;
    background: var(--surface); border: 1px solid var(--border); border-radius: 999px; box-shadow: var(--shadow);
    font-size: 13px; font-weight: 500; animation: in .16s ease-out; }
  @keyframes in { from { opacity: 0; transform: translateY(4px); } to { opacity: 1; transform: none; } }
  .toast span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .toast.clickable { cursor: pointer; }
  .toast.clickable:hover { border-color: var(--accent); }
  .ic { flex: none; width: 20px; height: 20px; border-radius: 50%; display: grid; place-items: center; color: #fff; }
  .ic svg { width: 11px; height: 11px; }
  .ok .ic { background: #16a34a; } .issue .ic { background: #d97706; } .error .ic { background: #dc2626; } .info .ic { background: var(--grad); }
`;

const ICONS: Record<ToastPayload["variant"], JSX.Element> = {
  ok: <path d="M2 6.5l2.5 2.5L10 3.5" />,
  issue: <path d="M6 2.5v4.5M6 9.5v.01" />,
  error: <path d="M3 3l6 6M9 3l-6 6" />,
  info: <path d="M6 5.5v4M6 2.8v.01" />,
};

function Toast() {
  const [t, setT] = useState<ToastPayload | null>(null);
  useEffect(() => {
    const un = onToast(setT);
    return () => {
      un.then((f) => f());
    };
  }, []);
  if (!t) return null;
  return (
    <>
      <style>{css}</style>
      <div key={t.text + t.variant} className={`toast ${t.variant} ${t.clickable ? "clickable" : ""}`} onClick={() => t.clickable && api.toastClicked()}>
        <span className="ic">
          <svg viewBox="0 0 12 12" fill="none" stroke="#fff" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">{ICONS[t.variant]}</svg>
        </span>
        <span>{t.text}</span>
      </div>
    </>
  );
}

ReactDOM.createRoot(document.getElementById("root")!).render(<Toast />);
