import { useRef } from "react";
import ReactDOM from "react-dom/client";
import "../shared/theme.css";
import { api } from "../shared/api";
import { LogoMark } from "../shared/Logo";

const css = `
  html, body, #root { width: 100%; height: 100%; }
  .wrap { position: relative; width: 56px; height: 56px; }
  .fix { position: absolute; left: 8px; top: 12px; width: 40px; height: 40px; border-radius: 50%; padding: 0;
    border: 2px solid rgba(255,255,255,.95); background: var(--grad); box-shadow: 0 6px 18px rgba(2,132,199,.45), 0 1px 3px rgba(0,0,0,.25);
    display: grid; place-items: center; cursor: pointer; touch-action: none; transition: transform .12s, box-shadow .12s; }
  .fix svg { width: 30px; height: 30px; pointer-events: none; }
  .wrap:hover .fix { transform: scale(1.07); box-shadow: 0 8px 22px rgba(2,132,199,.6), 0 1px 3px rgba(0,0,0,.25); }
  .fix.dragging { cursor: grabbing; transform: scale(1.1); }
  .fix:active { transform: scale(.96); }
  .close { position: absolute; left: 36px; top: 4px; width: 20px; height: 20px; border-radius: 50%; padding: 0;
    display: grid; place-items: center; background: #27272a; color: #fff; border: 2px solid #fff;
    box-shadow: 0 1px 4px rgba(0,0,0,.35); opacity: 0; transform: scale(.5); pointer-events: none;
    transition: opacity .12s, transform .12s, background .12s; }
  .close svg { width: 8px; height: 8px; }
  .wrap:hover .close { opacity: 1; transform: none; pointer-events: auto; }
  .close:hover { background: #dc2626; border-color: #fff; }
`;

const DRAG_THRESHOLD = 4;

function FixButton() {
  const start = useRef<{ x: number; y: number } | null>(null);
  const dragging = useRef(false);
  const btn = useRef<HTMLButtonElement>(null);

  const onDown = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    start.current = { x: e.screenX, y: e.screenY };
    dragging.current = false;
  };
  const onMove = (e: React.PointerEvent) => {
    if (!start.current) return;
    if (!dragging.current) {
      if (Math.hypot(e.screenX - start.current.x, e.screenY - start.current.y) < DRAG_THRESHOLD) return;
      dragging.current = true;
      btn.current?.classList.add("dragging");
      api.fixButtonDrag("begin");
    }
    api.fixButtonDrag("move");
  };
  const onUp = (e: React.PointerEvent) => {
    if (!start.current) return;
    e.currentTarget.releasePointerCapture(e.pointerId);
    start.current = null;
    if (dragging.current) {
      dragging.current = false;
      btn.current?.classList.remove("dragging");
      api.fixButtonDrag("end");
    } else {
      api.fixButtonClicked();
    }
  };

  return (
    <div className="wrap" onMouseEnter={() => api.fixButtonHover(true)} onMouseLeave={() => api.fixButtonHover(false)}>
      <button ref={btn} className="fix" title="Fix grammar · drag to move" onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp}>
        <svg viewBox="0 0 100 100"><LogoMark /></svg>
      </button>
      <button className="close" title="Turn off the floating button" onClick={(e) => { e.stopPropagation(); api.dismissFixButton(); }}>
        <svg viewBox="0 0 10 10"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7" stroke="#fff" strokeWidth="2" strokeLinecap="round" /></svg>
      </button>
    </div>
  );
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <>
    <style>{css}</style>
    <FixButton />
  </>
);
