import { useEffect, useState } from "react";
import { api } from "../shared/api";
import { Logo } from "../shared/Logo";
import { Section } from "./ui";

export const PRIVACY_POINTS = [
  "Quick fix runs entirely on your PC. Text is only sent anywhere if you set up an AI model, and then only to the endpoint you choose.",
  "TextFixr has no servers and no accounts. Results are cached in memory only and cleared when you quit.",
  "API keys are kept in Windows Credential Manager, never in the settings file or logs. Logs never contain your text.",
  "TextFixr briefly uses the clipboard to read and paste text, then restores your previous text clipboard.",
  "Auto mode is opt-in. Password fields, excluded apps and TextFixr's own windows are never checked.",
];

export function PrivacyTab() {
  const [version, setVersion] = useState("");
  const [cleared, setCleared] = useState(false);
  useEffect(() => { api.appInfo().then((i) => setVersion(i.version)); }, []);

  return (
    <>
      <Section title="Privacy">
        <ul className="points">{PRIVACY_POINTS.map((p) => <li key={p}>{p}</li>)}</ul>
        <div className="inline" style={{ marginTop: 10 }}>
          <button onClick={async () => { await api.clearCache(); setCleared(true); setTimeout(() => setCleared(false), 2000); }}>Clear result cache</button>
          {cleared && <span className="ok">Cleared</span>}
        </div>
      </Section>

      <Section title="Known limitations">
        <ul className="points">
          <li>Apps running as administrator ignore simulated keys; TextFixr then copies the fix so you can paste it.</li>
          <li>Only text on the clipboard is preserved (images and files are not restored).</li>
          <li>If Auto mode can't verify the typed text before replacing it, it copies the fix to your clipboard instead.</li>
        </ul>
      </Section>

      <Section title="About">
        <div className="about">
          <Logo size={44} />
          <div>
            <div className="row-label">TextFixr {version && `v${version}`}</div>
            <div className="row-hint">Grammar fixes for any Windows app. Quick fix powered by Harper (Apache-2.0); built-in model LFM2.5 by Liquid AI (LFM 1.0 license).</div>
          </div>
        </div>
      </Section>
    </>
  );
}
