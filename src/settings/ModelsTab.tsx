import { useState } from "react";
import { api, errText } from "../shared/api";
import type { ModelProfile } from "../shared/types";
import type { SettingsCtx } from "./useSettings";
import { BuiltinModelCard } from "./BuiltinModelCard";
import { Section } from "./ui";

interface Preset {
  label: string;
  base_url: string;
  model: string;
  kind: ModelProfile["kind"];
  json_mode: boolean;
  timeout_secs: number;
}

const PRESETS: Preset[] = [
  { label: "OpenAI", base_url: "https://api.openai.com/v1", model: "gpt-4o-mini", kind: "Cloud", json_mode: true, timeout_secs: 20 },
  { label: "OpenRouter", base_url: "https://openrouter.ai/api/v1", model: "openai/gpt-4o-mini", kind: "Cloud", json_mode: true, timeout_secs: 20 },
  { label: "Groq", base_url: "https://api.groq.com/openai/v1", model: "llama-3.1-8b-instant", kind: "Cloud", json_mode: true, timeout_secs: 20 },
  { label: "Ollama (local)", base_url: "http://localhost:11434/v1", model: "qwen2.5:7b-instruct", kind: "Local", json_mode: true, timeout_secs: 60 },
  { label: "LM Studio (local)", base_url: "http://localhost:1234/v1", model: "", kind: "Local", json_mode: false, timeout_secs: 60 },
  { label: "Custom", base_url: "", model: "", kind: "Cloud", json_mode: true, timeout_secs: 20 },
];

const headersToText = (h: [string, string][]) => h.map(([k, v]) => `${k}: ${v}`).join("\n");
const textToHeaders = (t: string): [string, string][] =>
  t.split("\n").map((l) => l.trim()).filter(Boolean).map((l) => {
    const i = l.indexOf(":");
    return i < 0 ? ([l, ""] as [string, string]) : ([l.slice(0, i).trim(), l.slice(i + 1).trim()] as [string, string]);
  });

function newProfile(p: Preset): ModelProfile {
  return {
    id: crypto.randomUUID(),
    name: p.label === "Custom" ? "My model" : p.label.replace(" (local)", ""),
    base_url: p.base_url, model: p.model, kind: p.kind, json_mode: p.json_mode,
    temperature: 0.2, timeout_secs: p.timeout_secs, extra_headers: [],
  };
}

function Editor({ ctx, initial, isNew, onClose }: { ctx: SettingsCtx; initial: ModelProfile; isNew: boolean; onClose: () => void }) {
  const [p, setP] = useState(initial);
  const [headers, setHeaders] = useState(headersToText(initial.extra_headers));
  const [keyInput, setKeyInput] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const s = ctx.view!.settings;
  const keyHint = ctx.view!.keys[p.id] ?? null;
  const patch = (x: Partial<ModelProfile>) => setP({ ...p, ...x });

  const persist = async (): Promise<boolean> => {
    const prof = { ...p, extra_headers: textToHeaders(headers) };
    const exists = s.profiles.some((x) => x.id === prof.id);
    const profiles = exists ? s.profiles.map((x) => (x.id === prof.id ? prof : x)) : [...s.profiles, prof];
    const ok = await ctx.save({ profiles, active_profile_id: s.active_profile_id ?? prof.id });
    if (ok && keyInput.trim()) {
      await api.setApiKey(prof.id, keyInput.trim());
      setKeyInput("");
    }
    return ok;
  };

  const run = async (fn: () => Promise<void>) => {
    setBusy(true); setStatus(null);
    try { await fn(); } catch (e) { setStatus({ ok: false, text: errText(e) }); }
    setBusy(false);
  };

  return (
    <div className="card">
      <div className="field"><label className="lbl">Name</label>
        <input className="wide" value={p.name} onChange={(e) => patch({ name: e.target.value })} /></div>
      <div className="field"><label className="lbl">Base URL</label>
        <input className="wide" value={p.base_url} onChange={(e) => patch({ base_url: e.target.value })} placeholder="https://api.openai.com/v1" /></div>
      <div className="field"><label className="lbl">Model</label>
        <input className="wide" list="model-list" value={p.model} onChange={(e) => patch({ model: e.target.value })} />
        <datalist id="model-list">{models.map((m) => <option key={m} value={m} />)}</datalist>
        <div style={{ marginTop: 6 }}>
          <button disabled={busy || !p.base_url} onClick={() => run(async () => {
            const list = await api.listModels(p.base_url, keyHint ? p.id : undefined);
            setModels(list);
            setStatus({ ok: true, text: `${list.length} models found` });
          })}>Fetch models</button>
        </div></div>
      <div className="field"><label className="lbl">API key</label>
        <div className="inline">
          <input type="password" autoComplete="off" value={keyInput} placeholder={keyHint ? `Saved: ${keyHint}` : "Not set (optional for local servers)"}
            onChange={(e) => setKeyInput(e.target.value)} style={{ flex: 1 }} />
          {keyHint && <button className="danger" onClick={() => run(async () => { await api.deleteApiKey(p.id); setStatus({ ok: true, text: "Key removed" }); })}>Remove key</button>}
        </div>
        <div className="hint">Stored in Windows Credential Manager. Never shown again.</div></div>
      <div className="inline">
        <label className="check"><input className="switch" type="checkbox" checked={p.kind === "Local"} onChange={(e) => patch({ kind: e.target.checked ? "Local" : "Cloud" })} /> Local server</label>
        <label className="check"><input className="switch" type="checkbox" checked={p.json_mode} onChange={(e) => patch({ json_mode: e.target.checked })} /> JSON mode</label>
        <label className="check">Temp <input className="num" type="number" step={0.1} min={0} max={2} value={p.temperature} onChange={(e) => patch({ temperature: Number(e.target.value) })} /></label>
        <label className="check">Timeout (s) <input className="num" type="number" min={5} max={300} value={p.timeout_secs} onChange={(e) => patch({ timeout_secs: Number(e.target.value) || 20 })} /></label>
      </div>
      <details><summary>Extra headers</summary>
        <textarea rows={3} value={headers} placeholder="HTTP-Referer: https://example.com" onChange={(e) => setHeaders(e.target.value)} /></details>

      {status && <div className={status.ok ? "ok" : "err"}>{status.text}</div>}
      <div className="inline" style={{ marginTop: 12 }}>
        <button className="primary" disabled={busy || !p.name || !p.base_url || !p.model} onClick={() => run(async () => { if (await persist()) onClose(); })}>{isNew ? "Add profile" : "Save"}</button>
        <button disabled={busy || !p.base_url || !p.model} onClick={() => run(async () => {
          if (!(await persist())) return;
          const r = await api.testProfile(p.id);
          setStatus({ ok: r.ok, text: `${r.message} (${r.latency_ms} ms)` });
        })}>Test connection</button>
        <button onClick={onClose}>Close</button>
      </div>
    </div>
  );
}

export function ModelsTab({ ctx }: { ctx: SettingsCtx }) {
  const s = ctx.view!.settings;
  const [editing, setEditing] = useState<{ profile: ModelProfile; isNew: boolean } | null>(null);
  const [preset, setPreset] = useState("OpenAI");

  return (
    <>
      <Section title="Built-in">
        <BuiltinModelCard ctx={ctx} />
      </Section>
      <Section title="Cloud & local servers">
      <p className="row-hint" style={{ marginTop: 0 }}>Any OpenAI-compatible Chat Completions endpoint: OpenAI, OpenRouter, Groq, Ollama, LM Studio…</p>
      {s.profiles.filter((p) => p.kind !== "Embedded").map((p) => (
        <div className="card" key={p.id}>
          <div className="row">
            <label className="check">
              <input type="radio" name="active" checked={s.active_profile_id === p.id} onChange={() => ctx.save({ active_profile_id: p.id })} />
              <span><strong>{p.name}</strong> <span className="muted">· {p.model} · {ctx.view!.keys[p.id] ? "key set" : "no key"}</span></span>
            </label>
            <span className="inline">
              <button onClick={() => setEditing({ profile: p, isNew: false })}>Edit</button>
              <button className="danger" onClick={async () => {
                if (!confirm(`Delete “${p.name}”?`)) return;
                await api.deleteApiKey(p.id).catch(() => {});
                const profiles = s.profiles.filter((x) => x.id !== p.id);
                ctx.save({ profiles, active_profile_id: s.active_profile_id === p.id ? profiles[0]?.id ?? null : s.active_profile_id });
                if (editing?.profile.id === p.id) setEditing(null);
              }}>Delete</button>
            </span>
          </div>
        </div>
      ))}
      {editing ? (
        <Editor key={editing.profile.id} ctx={ctx} initial={editing.profile} isNew={editing.isNew} onClose={() => setEditing(null)} />
      ) : (
        <div className="inline">
          <select value={preset} onChange={(e) => setPreset(e.target.value)}>{PRESETS.map((p) => <option key={p.label}>{p.label}</option>)}</select>
          <button className="primary" onClick={() => setEditing({ profile: newProfile(PRESETS.find((p) => p.label === preset)!), isNew: true })}>Add profile</button>
        </div>
      )}
      </Section>
    </>
  );
}
