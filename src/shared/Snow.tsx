import { useEffect, useRef } from "react";

interface Flake { x: number; y: number; r: number; vy: number; drift: number; phase: number; a: number }

/**
 * Gentle falling snow on a canvas. Cheap: a few dozen flakes, paused while the window is
 * hidden, and a still frame for people who prefer reduced motion.
 */
export function Snow({ density = 1, className = "snow" }: { density?: number; className?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current!;
    const ctx = canvas.getContext("2d")!;
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const dark = window.matchMedia("(prefers-color-scheme: dark)");
    let flakes: Flake[] = [];
    let w = 0, h = 0, raf = 0, last = performance.now();

    const make = (top: boolean): Flake => {
      const r = Math.random() < 0.2 ? 2.4 + Math.random() * 1.8 : 1 + Math.random() * 1.6;
      return {
        x: Math.random() * w, y: top ? -10 : Math.random() * h, r,
        vy: 12 + r * 9 + Math.random() * 8, drift: 6 + Math.random() * 14,
        phase: Math.random() * Math.PI * 2, a: 0.45 + Math.random() * 0.5,
      };
    };
    const resize = () => {
      const dpr = window.devicePixelRatio || 1;
      w = canvas.clientWidth; h = canvas.clientHeight;
      canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const n = Math.round(((w * h) / 9000) * density);
      flakes = Array.from({ length: Math.min(140, Math.max(12, n)) }, () => make(false));
    };
    const draw = () => {
      ctx.clearRect(0, 0, w, h);
      const color = dark.matches ? "252,129,129" : "239,68,68";
      const edge = dark.matches ? "248,113,113" : "220,38,38";
      for (const f of flakes) {
        ctx.beginPath();
        ctx.arc(f.x, f.y, f.r, 0, Math.PI * 2);
        ctx.fillStyle = `rgba(${color},${f.a})`;
        ctx.shadowColor = `rgba(${edge},${dark.matches ? 0.5 : 0.35})`;
        ctx.shadowBlur = f.r * 3;
        ctx.fill();
        if (!dark.matches) {
          // a faint rim for a crisp edge
          ctx.shadowBlur = 0;
          ctx.lineWidth = 0.6;
          ctx.strokeStyle = `rgba(${edge},${0.22 * f.a})`;
          ctx.stroke();
        }
      }
    };
    const step = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      for (const f of flakes) {
        f.phase += dt * 0.9;
        f.y += f.vy * dt;
        f.x += Math.sin(f.phase) * f.drift * dt;
        if (f.y > h + 8) Object.assign(f, make(true));
        if (f.x < -8) f.x = w + 8;
        if (f.x > w + 8) f.x = -8;
      }
      draw();
      raf = requestAnimationFrame(step);
    };
    const start = () => {
      cancelAnimationFrame(raf);
      if (document.hidden) return;
      if (reduce) { draw(); return; }
      last = performance.now();
      raf = requestAnimationFrame(step);
    };

    resize();
    start();
    const ro = new ResizeObserver(() => { resize(); if (reduce) draw(); });
    ro.observe(canvas);
    document.addEventListener("visibilitychange", start);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      document.removeEventListener("visibilitychange", start);
    };
  }, [density]);

  return <canvas ref={ref} className={className} aria-hidden="true" />;
}
