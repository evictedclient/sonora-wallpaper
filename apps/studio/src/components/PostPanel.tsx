import type { PostFx, WallpaperDoc } from "../types";

const FIELDS: { key: keyof PostFx; label: string; min: number; max: number; step: number; hint: string }[] = [
  { key: "bloom", label: "Bloom strength", min: 0, max: 3, step: 0.01, hint: "Glow added from bright areas" },
  { key: "bloom_threshold", label: "Bloom threshold", min: 0, max: 2, step: 0.01, hint: "Brightness where bloom starts" },
  { key: "exposure", label: "Exposure", min: 0.05, max: 6, step: 0.01, hint: "Scene brightness before tone mapping" },
  { key: "vignette", label: "Vignette", min: 0, max: 1, step: 0.01, hint: "Darkening toward the edges" },
  { key: "grain", label: "Film grain", min: 0, max: 0.5, step: 0.005, hint: "Fine animated noise" },
  { key: "chromatic", label: "Chromatic aberration", min: 0, max: 1, step: 0.01, hint: "Colour fringing toward the edges" },
  { key: "saturation", label: "Saturation", min: 0, max: 2.5, step: 0.01, hint: "Colour intensity" },
  { key: "contrast", label: "Contrast", min: 0.2, max: 3, step: 0.01, hint: "Tonal contrast before tone mapping" },
];

export function PostPanel({
  doc,
  mutate,
}: {
  doc: WallpaperDoc;
  mutate: (fn: (draft: WallpaperDoc) => void, coalesceKey?: string) => void;
}) {
  return (
    <div className="post-pane">
      {FIELDS.map((f) => {
        const value = doc.post[f.key];
        const pct = Math.max(0, Math.min(100, ((value - f.min) / (f.max - f.min)) * 100));
        return (
          <div key={f.key}>
            <div className="slider-row">
              <span className="slider-label" style={{ color: "var(--text)", fontWeight: 560 }}>
                {f.label}
              </span>
              <span className="slider-value">{Math.round(value * 1000) / 1000}</span>
              <input
                type="range"
                min={f.min}
                max={f.max}
                step={f.step}
                value={value}
                style={{ ["--fill" as string]: `${pct}%` }}
                onChange={(e) => {
                  const v = parseFloat(e.target.value);
                  mutate((d) => {
                    d.post[f.key] = v;
                  }, `post-${f.key}`);
                }}
              />
            </div>
            <div className="empty-note" style={{ paddingTop: 2 }}>
              {f.hint}. Graph outputs to <span style={{ fontFamily: "var(--font-mono)" }}>post:{f.key}</span> override this value while bound.
            </div>
          </div>
        );
      })}
    </div>
  );
}
