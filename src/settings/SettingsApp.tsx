import { useEffect, useState } from "react";
import { useSettings } from "./useSettings";
import { GeneralTab } from "./GeneralTab";
import { ModelsTab } from "./ModelsTab";
import { AutoModeTab } from "./AutoModeTab";
import { PrivacyTab, PRIVACY_POINTS } from "./PrivacyTab";
import { Logo } from "../shared/Logo";
import { api } from "../shared/api";
import { Snow } from "../shared/Snow";
import { TitleBar } from "./TitleBar";

type Page = "general" | "models" | "auto" | "privacy";

const PAGES: { id: Page; label: string; title: string; sub: string; icon: JSX.Element }[] = [
  {
    id: "general", label: "General", title: "General", sub: "How and when TextFixr checks your writing.",
    icon: <><circle cx="10" cy="10" r="2.6" /><path d="M10 2.5v2M10 15.5v2M2.5 10h2M15.5 10h2M4.7 4.7l1.4 1.4M13.9 13.9l1.4 1.4M4.7 15.3l1.4-1.4M13.9 6.1l1.4-1.4" /></>,
  },
  {
    id: "models", label: "Models", title: "Models", sub: "The AI that writes smarter fixes and alternatives.",
    icon: <><rect x="3" y="4" width="14" height="12" rx="3" /><path d="M7 9h.01M13 9h.01M7.5 12.5h5" /></>,
  },
  {
    id: "auto", label: "Auto mode", title: "Auto mode", sub: "Check what you type, automatically, after you pause.",
    icon: <path d="M11 2.5L4.5 11H10l-1 6.5L15.5 9H10l1-6.5z" />,
  },
  {
    id: "privacy", label: "Privacy & About", title: "Privacy & About", sub: "What leaves your PC, and what never does.",
    icon: <path d="M10 2.5l6 2.5v4.5c0 4-2.6 6.6-6 8-3.4-1.4-6-4-6-8V5l6-2.5z" />,
  },
];

function NavIcon({ children }: { children: JSX.Element }) {
  return (
    <svg viewBox="0 0 20 20" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
      {children}
    </svg>
  );
}

export function SettingsApp() {
  const ctx = useSettings();
  const [page, setPage] = useState<Page>("general");
  const [agree, setAgree] = useState(false);
  const [version, setVersion] = useState("");
  useEffect(() => { api.appInfo().then((i) => setVersion(i.version)).catch(() => {}); }, []);

  if (!ctx.view)
    return (
      <div className="frame">
        <TitleBar />
        {ctx.error && <div className="err" style={{ padding: 20 }}>{ctx.error}</div>}
      </div>
    );
  const s = ctx.view.settings;

  if (!s.privacy_notice_accepted) {
    return (
      <div className="frame">
      <TitleBar subtitle="Welcome" />
      <div className="welcome">
        <Snow density={1.4} />
        <div className="welcome-card">
          <Logo size={64} />
          <h1>Welcome to TextFixr</h1>
          <p className="lead">Fix English grammar in any Windows app. Select text, then press <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>G</kbd> or click the floating button.</p>
          <div className="section-title">Before you start</div>
          <ul className="points">{PRIVACY_POINTS.map((p) => <li key={p}>{p}</li>)}</ul>
          <label className="agree">
            <input type="checkbox" checked={agree} onChange={(e) => setAgree(e.target.checked)} />
            I understand that, if I set up an AI model, my text is sent to the endpoint I configure.
          </label>
          <button className="primary big" disabled={!agree}
            onClick={async () => { if (await ctx.save({ privacy_notice_accepted: true })) setPage("models"); }}>
            Get started
          </button>
        </div>
      </div>
      </div>
    );
  }

  const cur = PAGES.find((p) => p.id === page)!;
  return (
    <div className="frame">
    <TitleBar subtitle={cur.title} />
    <div className="shell">
      <Snow />
      <aside className="side">
        <div className="brand">
          <Logo size={30} />
          <div>
            <div className="brand-name">TextFixr</div>
            <div className="brand-sub">{s.paused ? "Paused" : s.mode === "Auto" ? "Auto mode" : "Ready"} · {s.hotkey}</div>
          </div>
        </div>
        <nav>
          {PAGES.map((p) => (
            <button key={p.id} className={`nav ${p.id === page ? "active" : ""}`} onClick={() => setPage(p.id)}>
              <NavIcon>{p.icon}</NavIcon>
              {p.label}
            </button>
          ))}
        </nav>
        <div className="side-foot">
          <label className="pause">
            <input className="switch" type="checkbox" checked={!s.paused} onChange={(e) => ctx.save({ paused: !e.target.checked })} />
            <span>{s.paused ? "Paused" : "Active"}</span>
          </label>
          <div className="ver">{version && `v${version}`}</div>
        </div>
      </aside>
      <main className="content">
        <header className="page-head">
          <h1>{cur.title}</h1>
          <p>{cur.sub}</p>
        </header>
        {s.profiles.length === 0 && page !== "models" && (
          <div className="banner">
            <span>No AI model yet. Quick fix still works offline.</span>
            <button onClick={() => setPage("models")}>Add a model</button>
          </div>
        )}
        {ctx.error && <div className="banner error">{ctx.error}</div>}
        <div className="page" key={page}>
          {page === "general" && <GeneralTab ctx={ctx} />}
          {page === "models" && <ModelsTab ctx={ctx} />}
          {page === "auto" && <AutoModeTab ctx={ctx} />}
          {page === "privacy" && <PrivacyTab />}
        </div>
      </main>
    </div>
    </div>
  );
}
