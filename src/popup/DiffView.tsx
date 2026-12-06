import { diffWords } from "diff";

/** Corrected text with deletions struck through (red) and insertions highlighted (green). */
export function DiffView({ original, corrected }: { original: string; corrected: string }) {
  const parts = diffWords(original, corrected);
  return (
    <span>
      {parts.map((p, i) =>
        p.added ? (
          <ins key={i} className="ins">
            {p.value}
          </ins>
        ) : p.removed ? (
          <del key={i} className="del">
            {p.value}
          </del>
        ) : (
          <span key={i}>{p.value}</span>
        )
      )}
    </span>
  );
}
