import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { AudioFrame, AudioSettings, AudioStatus, Settings } from "../types";
import { Icon } from "./Icons";

interface Props {
  settings: Settings;
  audioStatus: AudioStatus | null;
  onAudioSettings: (audio: AudioSettings) => Promise<void>;
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  const rr = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
}

function drawSpectrum(canvas: HTMLCanvasElement, bands: number[]) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  if (w === 0 || h === 0) return;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  ctx.strokeStyle = "rgba(255,255,255,0.055)";
  ctx.lineWidth = 1;
  for (let i = 1; i < 4; i += 1) {
    const y = (h * i) / 4;
    ctx.beginPath();
    ctx.moveTo(0, y);
    ctx.lineTo(w, y);
    ctx.stroke();
  }

  const n = 32;
  const gap = 3;
  const pad = 10;
  const bw = (w - gap * (n + 1)) / n;
  const grad = ctx.createLinearGradient(0, h - pad, 0, pad);
  grad.addColorStop(0, "#7de3d4");
  grad.addColorStop(0.55, "#f4b860");
  grad.addColorStop(1, "#ff7a9c");
  for (let i = 0; i < n; i += 1) {
    const v = Math.max(0, Math.min(1, bands[i] ?? 0));
    const bh = Math.max(2, v * (h - pad * 2));
    const x = gap + i * (bw + gap);
    const y = h - pad - bh;
    ctx.globalAlpha = 0.32 + 0.68 * v;
    ctx.fillStyle = grad;
    roundRect(ctx, x, y, bw, bh, 3);
    ctx.fill();
  }
  ctx.globalAlpha = 1;
}

function drawWaveform(canvas: HTMLCanvasElement, samples: number[]) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  if (w === 0 || h === 0) return;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  ctx.strokeStyle = "rgba(255,255,255,0.07)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(0, h / 2);
  ctx.lineTo(w, h / 2);
  ctx.stroke();

  if (samples.length === 0) return;
  const mid = h / 2;
  const amp = h * 0.42;
  ctx.beginPath();
  samples.forEach((s, i) => {
    const x = (i / Math.max(1, samples.length - 1)) * w;
    const y = mid - Math.max(-1, Math.min(1, s)) * amp;
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.strokeStyle = "#7de3d4";
  ctx.lineWidth = 1.8;
  ctx.lineJoin = "round";
  ctx.shadowColor = "rgba(125, 227, 212, 0.55)";
  ctx.shadowBlur = 8;
  ctx.stroke();
  ctx.shadowBlur = 0;
}

export function AudioView({ settings, audioStatus, onAudioSettings }: Props) {
  const [frame, setFrame] = useState<AudioFrame | null>(null);
  const [audio, setAudio] = useState<AudioSettings>(settings.audio);
  const specRef = useRef<HTMLCanvasElement>(null);
  const waveRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    setAudio(settings.audio);
  }, [settings.audio]);

  useEffect(() => {
    let cancelled = false;
    let inFlight = false;
    const tick = async () => {
      if (inFlight) return;
      inFlight = true;
      try {
        const f = await api.audioFrame();
        if (!cancelled) setFrame(f);
      } catch {
        /* transient */
      } finally {
        inFlight = false;
      }
    };
    void tick();
    const timer = window.setInterval(tick, 70);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    if (!frame) return;
    if (specRef.current) drawSpectrum(specRef.current, frame.bands);
    if (waveRef.current) drawWaveform(waveRef.current, frame.waveform);
  }, [frame]);

  const update = (patch: Partial<AudioSettings>) => {
    const next = { ...audio, ...patch };
    setAudio(next);
    void onAudioSettings(next);
  };

  const meters: { label: string; value: number; beat?: boolean }[] = frame
    ? [
        { label: "Level", value: frame.level },
        { label: "Bass", value: frame.bass },
        { label: "Mid", value: frame.mid },
        { label: "Treble", value: frame.treble },
        { label: "Beat", value: frame.beat, beat: true },
        { label: "Energy", value: frame.energy },
      ]
    : [];

  const active = audioStatus?.active ?? false;

  return (
    <div className="view narrow">
      <div className="page-head">
        <div>
          <div className="eyebrow">Audio analyser</div>
          <h1>What your desktop hears.</h1>
          <p className="sub">
            Sonora listens to your system output with WASAPI loopback, splits it into 32 frequency bands and detects beats in real time. Nothing is recorded and nothing leaves this PC.
          </p>
        </div>
        <span className={`pill ${active ? "mint" : "solar"}`}>
          <span className={`np-dot ${active ? "on" : "warn"}`} style={{ width: 5, height: 5 }} />
          {audioStatus?.source === "demo" ? "Demo signal" : active ? "Listening" : "Waiting for audio"}
        </span>
      </div>

      <div className="audio-grid">
        <div className="card">
          <div className="card-head">
            <div>
              <div className="eyebrow" style={{ marginBottom: 3 }}>
                Spectrum · 32 bands
              </div>
              <h3>Frequency energy</h3>
            </div>
            <span className="pill">{frame ? `${frame.tempo > 0 ? Math.round(frame.tempo) : "—"} BPM` : "— BPM"}</span>
          </div>
          <canvas ref={specRef} className="spectrum-canvas" />
          <canvas ref={waveRef} className="wave-canvas" />
        </div>

        <div className="card">
          <div className="card-head">
            <div>
              <div className="eyebrow" style={{ marginBottom: 3 }}>
                Live meters
              </div>
              <h3>Signal levels</h3>
            </div>
            <span className="pill mint">beat phase {frame ? frame.beat_phase.toFixed(2) : "—"}</span>
          </div>
          <div className="meter-grid">
            {meters.map((m) => (
              <div className={`meter ${m.beat ? "beat" : ""}`} key={m.label}>
                <div className="m-label">
                  <span>{m.label}</span>
                  <span>{Math.round(m.value * 100)}%</span>
                </div>
                <div className="m-value">{m.value.toFixed(2)}</div>
                <div className="m-bar">
                  <i style={{ width: `${Math.max(0, Math.min(100, m.value * 100))}%` }} />
                </div>
              </div>
            ))}
            {meters.length === 0 && <div className="empty-note">Waiting for the first audio frame…</div>}
          </div>
        </div>
      </div>

      <div className="settings-grid">
        <div className="card">
          <div className="card-head">
            <div>
              <div className="eyebrow" style={{ marginBottom: 3 }}>
                Input
              </div>
              <h3>Audio source and response</h3>
            </div>
          </div>
          <div className="form-stack">
            <div className="field">
              <label>Source</label>
              <div className="seg" style={{ alignSelf: "flex-start" }}>
                <button className={audio.source === "system" ? "on solar" : ""} onClick={() => update({ source: "system" })}>
                  System audio
                </button>
                <button className={audio.source === "demo" ? "on solar" : ""} onClick={() => update({ source: "demo" })}>
                  Demo signal
                </button>
              </div>
              <div className="empty-note" style={{ paddingTop: 2 }}>
                System audio captures whatever is playing on your default output device. Demo signal is a built-in synthetic track so you can preview wallpapers without music.
              </div>
            </div>
            <div className="field">
              <label>Sensitivity · {audio.sensitivity.toFixed(2)}×</label>
              <input
                type="range"
                min={0.25}
                max={4}
                step={0.01}
                value={audio.sensitivity}
                style={{ ["--fill" as string]: `${((audio.sensitivity - 0.25) / 3.75) * 100}%` }}
                onChange={(e) => update({ sensitivity: parseFloat(e.target.value) })}
              />
              <div className="empty-note" style={{ paddingTop: 0 }}>
                Boosts quiet music. Raise it if wallpapers barely move; lower it if they saturate.
              </div>
            </div>
            <div className="field">
              <label>Smoothing · {audio.smoothing.toFixed(2)}</label>
              <input
                type="range"
                min={0}
                max={0.95}
                step={0.01}
                value={audio.smoothing}
                style={{ ["--fill" as string]: `${(audio.smoothing / 0.95) * 100}%` }}
                onChange={(e) => update({ smoothing: parseFloat(e.target.value) })}
              />
              <div className="empty-note" style={{ paddingTop: 0 }}>
                Higher values make levels glide; lower values react faster and punchier.
              </div>
            </div>
          </div>
        </div>

        <div className="card">
          <div className="card-head">
            <div>
              <div className="eyebrow" style={{ marginBottom: 3 }}>
                Device
              </div>
              <h3>Capture status</h3>
            </div>
            <span className={`pill ${active ? "mint" : ""}`}>{active ? "Active" : "Idle"}</span>
          </div>
          <div className="kv">
            <span className="k">Device</span>
            <span className="v">{audioStatus?.device_name ?? (audioStatus?.source === "demo" ? "Built-in demo signal" : "—")}</span>
          </div>
          <div className="kv">
            <span className="k">Source</span>
            <span className="v">{audioStatus?.source === "demo" ? "demo" : "system loopback"}</span>
          </div>
          <div className="kv">
            <span className="k">Sample rate</span>
            <span className="v">{audioStatus ? `${audioStatus.sample_rate} Hz` : "—"}</span>
          </div>
          <div className="kv">
            <span className="k">Channels</span>
            <span className="v">{audioStatus?.channels ?? "—"}</span>
          </div>
          <div className="kv">
            <span className="k">Buffer latency</span>
            <span className="v">{audioStatus ? `${audioStatus.latency_ms} ms` : "—"}</span>
          </div>
          <div className="kv">
            <span className="k">Tempo estimate</span>
            <span className="v">{audioStatus && audioStatus.bpm > 0 ? `${Math.round(audioStatus.bpm)} BPM` : "—"}</span>
          </div>
          {audioStatus?.error && (
            <div className="code-status err" style={{ marginTop: 10 }}>
              {audioStatus.error}
            </div>
          )}
          <div className="audio-status-row">
            <Icon name="audio" size={14} />
            <span className="empty-note" style={{ padding: 0 }}>
              {audioStatus?.source === "demo"
                ? "The demo signal is playing. Switch to System audio to react to real music."
                : active
                  ? "Loopback capture is running. Play music and watch the bands move."
                  : "Start playing audio on your default output device to wake the capture stream."}
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
