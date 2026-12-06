import { useState } from "react";
import type { SettingsCtx } from "./useSettings";
import type { EngineMode, Settings } from "../shared/types";
import { Row, Section, Segmented } from "./ui";

function hotkeyFromEvent(e: React.KeyboardEvent): string | null {
  const c = e.code;
  let key: string | null = null;
  if (/^Key[A-Z]$/.test(c)) key = c.slice(3);
  else if (/^Digit[0-9]$/.test(c)) key = c.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(c)) key = c;
  else if (c === "Space") key = "Space";
  if (!key) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean) as string[];
  if (mods.length === 0) return null;
  return [...mods, key].join("+");
}

function NumberInput(props: { value: number; min: number; max: number; step?: number; onChange: (n: number) => void }) {
  return (
    <input className="num" type="number" min={props.min} max={props.max} step={props.step ?? 1} value={props.value}
      onChange={(e) => { const n = Number(e.target.value); if (!Number.isNaN(n)) props.onChange(Math.min(props.max, Math.max(props.min, n))); }} />
  );
}

const ENGINE_HINT: Record<EngineMode, string> = {
  Both: "Instant offline fixes appear first, then the AI upgrades them with smarter fixes and alternatives.",
  Quick: "Instant and fully offline: spelling, typos and common grammar slips. No model or API key needed.",
  Llm: "Only the AI model you set up in Models. Slower, but catches more and writes alternatives.",
};

export function GeneralTab({ ctx }: { ctx: SettingsCtx }) {
  const s = ctx.view!.settings;
  const [recording, setRecording] = useState(false);
  const set = (p: Partial<Settings>) => ctx.save(p);

  return (
    <>
      <Section title="Checking">
        <Row label="Checker" hint={ENGINE_HINT[s.engine_mode]} stacked>
          <Segmented<EngineMode>
            value={s.engine_mode}
            onChange={(v) => set({ engine_mode: v })}
            options={[
              { value: "Both", label: "Quick fix + AI", badge: "Recommended" },
              { value: "Quick", label: "Quick fix only" },
              { value: "Llm", label: "AI only" },
            ]}
          />
        </Row>
        <Row label="Sensitivity" hint="Casual chat often skips capitals and final periods; “Major only” leaves those alone.">
          <select value={s.sensitivity} onChange={(e) => set({ sensitivity: e.target.value as Settings["sensitivity"] })}>
            <option value="MajorOnly">Major mistakes only</option>
            <option value="All">Everything</option>
          </select>
        </Row>
        <Row label="Alternative sentences" hint="How many rewrites the AI suggests besides the fix.">
          <select value={s.alternatives_count} onChange={(e) => set({ alternatives_count: Number(e.target.value) })}>
            {[0, 1, 2, 3, 4, 5].map((n) => <option key={n} value={n}>{n}</option>)}
          </select>
        </Row>
      </Section>

      <Section title="How to start a check">
        <Row label="Mode" hint={s.mode === "Auto" ? "Watches what you type system-wide. Password fields and excluded apps are skipped." : "Check only when you ask: hotkey or floating button."}>
          <Segmented
            value={s.mode}
            onChange={(v) => set({ mode: v })}
            options={[{ value: "Manual", label: "Manual" }, { value: "Auto", label: "Auto" }]}
          />
        </Row>
        <Row label="Hotkey" hint="Click, then press a combination with at least one modifier.">
          <input className={`hotkey ${recording ? "rec" : ""}`} readOnly value={recording ? "Press keys…" : s.hotkey}
            onFocus={() => { ctx.clearError(); setRecording(true); }}
            onBlur={() => setRecording(false)}
            onKeyDown={(e) => {
              e.preventDefault();
              if (e.key === "Escape") { (e.target as HTMLInputElement).blur(); return; }
              const hk = hotkeyFromEvent(e);
              if (hk) { (e.target as HTMLInputElement).blur(); set({ hotkey: hk }); }
            }} />
        </Row>
        <Row label="Floating button" hint="Appears next to text you select. Drag it to move it; hover and click × to turn it off.">
          <input className="switch" type="checkbox" checked={s.show_fix_button} onChange={(e) => set({ show_fix_button: e.target.checked })} />
        </Row>
      </Section>

      <Section title="System">
        <Row label="Start with Windows" hint="Run TextFixr in the tray when you sign in.">
          <input className="switch" type="checkbox" checked={s.autostart} onChange={(e) => set({ autostart: e.target.checked })} />
        </Row>
      </Section>

      <Section title="Advanced" collapsible>
        <Row label="Max characters per check"><NumberInput value={s.max_chars} min={10} max={20000} onChange={(n) => set({ max_chars: n })} /></Row>
        <Row label="Copy timeout (ms)" hint="How long to wait for the app to copy the selection. Raise for slow apps.">
          <NumberInput value={s.copy_timeout_ms} min={100} max={3000} onChange={(n) => set({ copy_timeout_ms: n })} />
        </Row>
        <Row label="Paste delay (ms)" hint="Wait after pasting before restoring your clipboard.">
          <NumberInput value={s.paste_delay_ms} min={50} max={2000} onChange={(n) => set({ paste_delay_ms: n })} />
        </Row>
        <Row label="Floating button visible for (ms)" hint="It stays while your pointer is over it.">
          <NumberInput value={s.fix_button_timeout_ms} min={1000} max={20000} step={500} onChange={(n) => set({ fix_button_timeout_ms: n })} />
        </Row>
      </Section>
    </>
  );
}
