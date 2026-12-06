import { useEffect, useState } from "react";
import { api, errText, onModelProgress, type LocalModelStatus } from "../shared/api";
import type { ModelProfile } from "../shared/types";
import type { SettingsCtx } from "./useSettings";

const PROFILE_ID = "builtin-lfm25";

const builtinProfile = (): ModelProfile => ({
  id: PROFILE_ID,
  name: "Built-in (offline)",
  base_url: "",
  model: "LFM2.5 1.2B (built-in, offline)",
  kind: "Embedded",
  json_mode: false,
  temperature: 0,
  timeout_secs: 90,
  extra_headers: [],
});

/** Offline model that needs no API key: downloaded once, runs on this PC. */
export function BuiltinModelCard({ ctx }: { ctx: SettingsCtx }) {
  const s = ctx.view!.settings;
  const [st, setSt] = useState<LocalModelStatus | null>(null);
  const [pct, setPct] = useState(0);
  const [err, setErr] = useState<string | null>(null);
  const [testMsg, setTestMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = () => api.localModelStatus().then(setSt).catch(() => {});
  useEffect(() => {
    refresh();
    const un = onModelProgress((p) => setPct(Math.min(100, Math.round((p.downloaded / p.total) * 100))));
    return () => {
      un.then((f) => f());
    };
  }, []);

  const added = s.profiles.some((p) => p.id === PROFILE_ID);
  const active = s.active_profile_id === PROFILE_ID;

  const download = async () => {
    setErr(null);
    setPct(0);
    setSt((x) => (x ? { ...x, downloading: true } : x));
    try {
      await api.downloadLocalModel();
      await use();
    } catch (e) {
      setErr(errText(e));
    }
    refresh();
  };

  const use = async () => {
    const profiles = added ? s.profiles : [...s.profiles, builtinProfile()];
    await ctx.save({ profiles, active_profile_id: PROFILE_ID });
  };

  const remove = async () => {
    if (!confirm("Delete the downloaded model (about 850 MB)?")) return;
    await api.deleteLocalModel().catch((e) => setErr(errText(e)));
    const profiles = s.profiles.filter((p) => p.id !== PROFILE_ID);
    await ctx.save({ profiles, active_profile_id: active ? profiles[0]?.id ?? null : s.active_profile_id });
    refresh();
  };

  const test = async () => {
    setBusy(true);
    setTestMsg(null);
    try {
      const r = await api.testProfile(PROFILE_ID);
      setTestMsg({ ok: r.ok, text: `${r.message} (${(r.latency_ms / 1000).toFixed(1)} s)` });
    } catch (e) {
      setTestMsg({ ok: false, text: errText(e) });
    }
    setBusy(false);
  };

  if (!st) return null;
  return (
    <div className="card builtin">
      <div className="row">
        <div>
          <strong>Built-in offline model</strong> <span className="pill">No API key</span>
          <div className="hint">
            LFM2.5 1.2B Instruct by Liquid AI · runs on your PC, your text never leaves it · ~{st.sizeMb} MB one-time download from huggingface.co ·{" "}
            <span title="LFM 1.0 License">LFM 1.0 license</span>. Slower and less accurate than cloud models.
          </div>
        </div>
      </div>
      {st.downloading && (
        <div style={{ marginTop: 10 }}>
          <div className="bar"><div className="bar-fill" style={{ width: `${pct}%` }} /></div>
          <div className="inline hint" style={{ justifyContent: "space-between" }}>
            <span>Downloading… {pct}%</span>
            <a href="#" onClick={(e) => { e.preventDefault(); api.cancelLocalDownload(); }}>Cancel</a>
          </div>
        </div>
      )}
      {err && <div className="err">{err}</div>}
      {testMsg && <div className={testMsg.ok ? "ok" : "err"}>{testMsg.text}</div>}
      <div className="inline" style={{ marginTop: 10 }}>
        {!st.installed && !st.downloading && <button className="primary" onClick={download}>Download &amp; use ({st.sizeMb} MB)</button>}
        {st.installed && !active && <button className="primary" onClick={use}>Use this model</button>}
        {st.installed && active && <span className="ok">✓ In use</span>}
        {st.installed && <button disabled={busy} onClick={async () => { if (!added) await use(); await test(); }}>{busy ? "Running…" : "Test"}</button>}
        {st.installed && <button className="danger" onClick={remove}>Delete</button>}
      </div>
    </div>
  );
}
