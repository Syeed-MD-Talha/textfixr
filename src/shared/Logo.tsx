/** TextFixr logo: glossy aqua squircle, white chat bubble with a check, and a sparkle. */
export function Logo({ size = 28 }: { size?: number }) {
  const id = `lg${size}`;
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" aria-hidden="true">
      <defs>
        <linearGradient id={id} x1="0.2" y1="0" x2="0.8" y2="1">
          <stop offset="0" stopColor="#5eead4" />
          <stop offset="0.45" stopColor="#22d3ee" />
          <stop offset="1" stopColor="#0284c7" />
        </linearGradient>
      </defs>
      <rect width="100" height="100" rx="23" fill={`url(#${id})`} />
      <ellipse cx="30" cy="-4" rx="65" ry="50" fill="#fff" opacity="0.18" />
      <LogoMark sparkle />
    </svg>
  );
}

/** The white chat bubble with a check (and optional sparkle), drawn in a 100x100 box. */
export function LogoMark({ sparkle = false }: { sparkle?: boolean }) {
  return (
    <g>
      <rect x="19" y="29" width="58" height="42" rx="14" fill="#fff" />
      <path d="M30.6 69 L26.6 83 L43 69 Z" fill="#fff" />
      <path d="M35 51 L44 60 L62.5 41.5" fill="none" stroke="#0891b2" strokeWidth="7.5" strokeLinecap="round" strokeLinejoin="round" />
      {sparkle && (
        <>
          <path d="M79 15.5 L81.2 21.8 L87.5 24 L81.2 26.2 L79 32.5 L76.8 26.2 L70.5 24 L76.8 21.8 Z" fill="#fff" />
          <path d="M86 36.5 L86.9 39.1 L89.5 40 L86.9 40.9 L86 43.5 L85.1 40.9 L82.5 40 L85.1 39.1 Z" fill="#fff" opacity="0.9" />
        </>
      )}
    </g>
  );
}
