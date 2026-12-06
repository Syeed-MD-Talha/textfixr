import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, errText, onPopupState } from "../shared/api";
import type { PopupState } from "../shared/types";
import { DiffView } from "./DiffView";
import { Logo } from "../shared/Logo";
import { Snow } from "../shared/Snow";

interface Option {
  text: string;
  keep?: boolean;
}

export function PopupApp() {
  const [state, setState] = useState<PopupState | null>(null);
  const [sel, setSel] = useState(0);
  const [notice, setNotice] = useState<string | null>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const [slow, setSlow] = useState(false);

  useEffect(() => {
    const un = onPopupState((s) => {
      setState(s);
      setSel(0);
      setNotice(null);
      window.focus();
    });
    api.popupReady().then((s) => s && setState(s));
    return () => {
      un.then((f) => f());
    };
  }, []);

  // Report content height so the backend can size the window.
  const kind = state?.kind ?? "none";
  useLayoutEffect(() => {
    const el = cardRef.current;
    if (!el) return;
    const report = () => api.popupResize(Math.ceil(el.getBoundingClientRect().height) + 14);
    report();
    const ro = new ResizeObserver(report);
    ro.observe(el);
    return () => ro.disconnect();
  }, [kind]);

  useEffect(() => {
    setSlow(false);
    if (state?.kind !== "loading") return;
    const t = setTimeout(() => setSlow(true), 4000);
    return () => clearTimeout(t);
  }, [state?.kind, state && "sessionId" in state ? state.sessionId : ""]);

  const options: Option[] =
    state?.kind === "result"
      ? [
          state.result.has_error ? { text: state.result.corrected } : { text: state.original, keep: true },
          ...state.result.alternatives.map((text) => ({ text })),
        ]
      : [];

  const apply = useCallback(
    async (i: number) => {
      if (state?.kind !== "result" || !options[i]) return;
      if (options[i].keep) {
        await api.dismissPopup();
        return;
      }
      try {
        await api.applyChoice(state.sessionId, options[i].text);
      } catch (e) {
        setNotice(errText(e));
      }
    },
    [state, options]
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        api.dismissPopup();
        return;
      }
      if (state?.kind !== "result" || options.length === 0) return;
      if (e.ctrlKey && (e.key === "c" || e.key === "C")) {
        e.preventDefault();
        api.copyChoice(options[sel].text);
        setNotice("Copied to clipboard");
      } else if (/^[1-9]$/.test(e.key) && !e.ctrlKey && !e.altKey) {
        const i = Number(e.key) - 1;
        if (i < options.length) {
          e.preventDefault();
          apply(i);
        }
      } else if (e.key === "Enter") {
        e.preventDefault();
        apply(sel);
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setSel((s) => (s + 1) % options.length);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setSel((s) => (s - 1 + options.length) % options.length);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [state, sel, options, apply]);

  if (!state) return null;

  return (
    <div className="card" ref={cardRef}>
      <Snow density={0.6} className="card-snow" />
      <button className="x" title="Close (Esc)" onClick={() => api.dismissPopup()}>×</button>
      {state.kind === "loading" && (
        <>
          <div className="orig">{state.original}</div>
          <div className="head">
            <span>
              <span className="spin" />
              Checking…
            </span>
          </div>
          {slow && <div className="msg info">Still working — the first check with the built-in model can take a while. Press Esc to cancel.</div>}
        </>
      )}

      {state.kind === "result" && (
        <>
          <div className={`head ${state.result.has_error ? "warn" : "ok"}`}>
            {state.result.has_error ? "Suggested fix" : "Looks good ✓"}
            {state.refining && (
              <span className="refining"><span className="spin" />Improving with AI…</span>
            )}
          </div>
          {options.map((o, i) => (
            <div
              key={i}
              className={`row ${i === sel ? "sel" : ""} ${o.keep ? "keeprow" : ""}`}
              onMouseEnter={() => setSel(i)}
              onClick={() => apply(i)}
            >
              <span className="badge">{i + 1}</span>
              <span className="txt">
                {o.keep ? (
                  <>
                    {o.text}
                    <span className="keep">Keep as is</span>
                  </>
                ) : i === 0 && state.result.has_error ? (
                  <DiffView original={state.original} corrected={o.text} />
                ) : (
                  o.text
                )}
              </span>
              <button
                className="copy"
                title="Copy"
                onClick={(e) => {
                  e.stopPropagation();
                  api.copyChoice(o.text);
                  setNotice("Copied to clipboard");
                }}
              >
                Copy
              </button>
            </div>
          ))}
          {state.note && <div className="msg info">{state.note}</div>}
          {notice && <div className="msg info">{notice}</div>}
          <div className="foot">
            <span className="brand"><Logo size={14} />{state.model}</span>
            <span className="keys"><kbd>1</kbd>{options.length > 1 && <>–<kbd>{options.length}</kbd></>} apply · <kbd>Esc</kbd> close · <a onClick={() => api.openSettings()}>Settings</a></span>
          </div>
        </>
      )}

      {state.kind === "error" && (
        <>
          <div className="orig">{state.original}</div>
          <div className="msg err">{state.message}</div>
          <div className="actions">
            {state.canRetry && (
              <button className="primary" onClick={() => api.retryCheck(state.sessionId)}>
                Retry
              </button>
            )}
            <button
              onClick={() => {
                api.openSettings();
                api.dismissPopup();
              }}
            >
              Open settings
            </button>
          </div>
        </>
      )}
    </div>
  );
}
