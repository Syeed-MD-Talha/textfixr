import { useState } from "react";
import { api, errText } from "../shared/api";
import type { SettingsCtx } from "./useSettings";
import { Row, Section } from "./ui";

export function AutoModeTab({ ctx }: { ctx: SettingsCtx }) {
  const s = ctx.view!.settings;
  const [manual, setManual] = useState("");
  const [picking, setPicking] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);

  const add = (exe: string) => {
    const e = exe.trim().toLowerCase();
    if (!e) return;
    const name = e.endsWith(".exe") ? e : `${e}.exe`;
    if (!s.excluded_apps.includes(name)) ctx.save({ excluded_apps: [...s.excluded_apps, name] });
  };

  return (
    <>
      <Section title="Auto mode">
        <Row label="Check while I type" hint="Never runs in password fields, excluded apps or TextFixr's own windows.">
          <input className="switch" type="checkbox" checked={s.mode === "Auto"} onChange={(e) => ctx.save({ mode: e.target.checked ? "Auto" : "Manual" })} />
        </Row>
        <Row label="Wait after I stop typing" hint={`${(s.auto_idle_delay_ms / 1000).toFixed(1)} seconds`}>
          <input type="range" min={500} max={5000} step={100} value={s.auto_idle_delay_ms}
            onChange={(e) => ctx.save({ auto_idle_delay_ms: Number(e.target.value) })} />
        </Row>
        <Row label="Minimum words" hint="Shorter text is not checked.">
          <input className="num" type="number" min={1} max={50} value={s.auto_min_words}
            onChange={(e) => ctx.save({ auto_min_words: Math.max(1, Number(e.target.value) || 1) })} />
        </Row>
        <Row label="Show “Looks good”" hint="A short confirmation when there is nothing to fix.">
          <input className="switch" type="checkbox" checked={s.auto_show_looks_good} onChange={(e) => ctx.save({ auto_show_looks_good: e.target.checked })} />
        </Row>
      </Section>

      <Section title="Excluded apps">
        <div className="tags">
          {s.excluded_apps.map((a) => (
            <span className="tag" key={a}>{a}<button title="Remove" onClick={() => ctx.save({ excluded_apps: s.excluded_apps.filter((x) => x !== a) })}>×</button></span>
          ))}
          {s.excluded_apps.length === 0 && <span className="muted">None</span>}
        </div>
        <div className="inline" style={{ marginTop: 12 }}>
          <input placeholder="app.exe" value={manual} onChange={(e) => setManual(e.target.value)} style={{ flex: 1 }}
            onKeyDown={(e) => { if (e.key === "Enter") { add(manual); setManual(""); } }} />
          <button onClick={() => { add(manual); setManual(""); }}>Add</button>
          <button disabled={picking} onClick={async () => {
            setPicking(true); setMsg("Switch to the app you want to exclude… (3 s)");
            try { const exe = await api.pickCurrentApp(); add(exe); setMsg(`Added ${exe}`); }
            catch (e) { setMsg(errText(e)); }
            setPicking(false);
          }}>Pick an open app…</button>
        </div>
        {msg && <div className="row-hint" style={{ marginTop: 6 }}>{msg}</div>}
      </Section>
    </>
  );
}
