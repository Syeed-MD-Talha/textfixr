import { useState, type ReactNode } from "react";

export function Section({ title, children, collapsible }: { title: string; children: ReactNode; collapsible?: boolean }) {
  const [open, setOpen] = useState(!collapsible);
  return (
    <section className="section">
      {collapsible ? (
        <button className="section-title toggle" onClick={() => setOpen(!open)}>
          <span className={`chev ${open ? "open" : ""}`}>›</span> {title}
        </button>
      ) : (
        <div className="section-title">{title}</div>
      )}
      {open && <div className="section-body">{children}</div>}
    </section>
  );
}

export function Row({ label, hint, children, stacked }: { label: string; hint?: ReactNode; children: ReactNode; stacked?: boolean }) {
  return (
    <div className={`row-item ${stacked ? "stacked" : ""}`}>
      <div className="row-text">
        <div className="row-label">{label}</div>
        {hint && <div className="row-hint">{hint}</div>}
      </div>
      <div className="row-control">{children}</div>
    </div>
  );
}

export function Segmented<T extends string>({
  value, onChange, options,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: string; badge?: string }[];
}) {
  return (
    <div className="seg" role="radiogroup">
      {options.map((o) => (
        <button key={o.value} role="radio" aria-checked={o.value === value} className={`seg-btn ${o.value === value ? "on" : ""}`} onClick={() => onChange(o.value)}>
          {o.label}
          {o.badge && <span className="seg-badge">{o.badge}</span>}
        </button>
      ))}
    </div>
  );
}
