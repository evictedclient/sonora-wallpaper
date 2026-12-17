import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorText } from "./api";
import { AudioView } from "./components/AudioView";
import { Icon } from "./components/Icons";
import { LibraryView } from "./components/LibraryView";
import { SettingsView } from "./components/SettingsView";
import { Sidebar, type ViewName } from "./components/Sidebar";
import { StudioView } from "./components/StudioView";
import type { AudioSettings, AudioStatus, Bootstrap, Settings } from "./types";

interface Toast {
  id: number;
  kind: "ok" | "error" | "info";
  text: string;
}

function Toasts({ toasts }: { toasts: Toast[] }) {
  return (
    <div className="toasts">
      {toasts.map((t) => (
        <div key={t.id} className={`toast ${t.kind}`}>
          <Icon
            name={t.kind === "ok" ? "check" : t.kind === "error" ? "alert" : "sparkles"}
            size={15}
            style={{ flex: "none", marginTop: 1, color: t.kind === "ok" ? "var(--mint)" : t.kind === "error" ? "var(--rose)" : "var(--solar)" }}
          />
          <span>{t.text}</span>
        </div>
      ))}
    </div>
  );
}

export default function App() {
  const [boot, setBoot] = useState<Bootstrap | null>(null);
  const bootRef = useRef<Bootstrap | null>(null);
  bootRef.current = boot;
  const [fatal, setFatal] = useState<string | null>(null);
  const [view, setView] = useState<ViewName>("library");
  const [studioId, setStudioId] = useState<string | null>(null);
  const [audioStatus, setAudioStatus] = useState<AudioStatus | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [thumbTick, setThumbTick] = useState(0);
  const toastSeq = useRef(0);

  const toast = useCallback((kind: "ok" | "error" | "info", text: string) => {
    const id = (toastSeq.current += 1);
    setToasts((prev) => [...prev.slice(-3), { id, kind, text }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4800);
  }, []);

  const load = useCallback(async () => {
    try {
      const b = await api.bootstrap();
      setBoot(b);
      setAudioStatus(b.audio_status);
      setFatal(null);
    } catch (e) {
      setFatal(errorText(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  // Poll engine + audio + settings while the window is open.
  useEffect(() => {
    if (!boot) return;
    let cancelled = false;
    let tick = 0;
    let inFlight = false;
    const poll = async () => {
      if (inFlight) return;
      inFlight = true;
      try {
        const [worker, audio, settings] = await Promise.all([
          api.workerStatus(),
          api.audioStatus(),
          api.getSettings(),
        ]);
        if (cancelled) return;
        setAudioStatus(audio);
        setBoot((b) => {
          if (!b) return b;
          const same = JSON.stringify(b.settings) === JSON.stringify(settings);
          return { ...b, worker, settings: same ? b.settings : settings };
        });
        tick += 1;
        if (tick % 4 === 0) {
          const [wallpapers, monitors] = await Promise.all([api.listWallpapers(), api.getMonitors()]);
          if (!cancelled) {
            setBoot((b) => (b ? { ...b, wallpapers, monitors } : b));
          }
        }
      } catch {
        /* transient poll error — try again next tick */
      } finally {
        inFlight = false;
      }
    };
    const timer = window.setInterval(poll, 2000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [boot !== null]);

  // Studio "Remix" asks the shell to reopen the new copy.
  useEffect(() => {
    const onOpen = (e: Event) => {
      const id = (e as CustomEvent<string>).detail;
      if (typeof id === "string" && id) {
        setStudioId(id);
        setView("studio");
      }
    };
    window.addEventListener("sonora:open-studio", onOpen);
    return () => window.removeEventListener("sonora:open-studio", onOpen);
  }, []);

  const refresh = useCallback(async () => {
    try {
      const [wallpapers, settings, monitors, worker] = await Promise.all([
        api.listWallpapers(),
        api.getSettings(),
        api.getMonitors(),
        api.workerStatus(),
      ]);
      setBoot((b) => (b ? { ...b, wallpapers, settings, monitors, worker } : b));
      setThumbTick((t) => t + 1);
    } catch (e) {
      toast("error", errorText(e));
    }
  }, [toast]);

  const applyWallpaper = useCallback(
    async (id: string) => {
      try {
        const name = bootRef.current?.wallpapers.find((w) => w.id === id)?.name ?? id;
        const settings = await api.applyWallpaper(id);
        setBoot((b) => (b ? { ...b, settings } : b));
        toast("ok", `Applied “${name}” to the desktop.`);
        const worker = await api.workerStatus();
        setBoot((b) => (b ? { ...b, worker } : b));
      } catch (e) {
        toast("error", errorText(e));
      }
    },
    [toast],
  );

  const assignMonitor = useCallback(
    async (monitor: string, wallpaper: string) => {
      try {
        const settings = await api.assignMonitor(monitor, wallpaper);
        setBoot((b) => (b ? { ...b, settings } : b));
        toast("ok", wallpaper ? "Monitor wallpaper updated." : "Monitor follows the default wallpaper again.");
      } catch (e) {
        toast("error", errorText(e));
      }
    },
    [toast],
  );

  const saveSettings = useCallback(async (next: Settings) => {
    const saved = await api.updateSettings(next);
    setBoot((b) => (b ? { ...b, settings: saved, autostart_enabled: saved.launch_at_startup } : b));
  }, []);

  const saveAudio = useCallback(
    async (audio: AudioSettings) => {
      try {
        const saved = await api.setAudioSettings(audio);
        setBoot((b) => (b ? { ...b, settings: saved } : b));
      } catch (e) {
        toast("error", errorText(e));
      }
    },
    [toast],
  );

  const openStudio = useCallback((id: string) => {
    setStudioId(id);
    setView("studio");
  }, []);

  const navigate = useCallback(
    (next: ViewName) => {
      if (next === "studio") {
        const id = studioId ?? bootRef.current?.settings.active_wallpaper;
        if (id) {
          setStudioId(id);
          setView("studio");
        }
        return;
      }
      setView(next);
    },
    [studioId],
  );

  if (fatal && !boot) {
    return (
      <div className="loading-screen">
        <div className="loading-inner" style={{ maxWidth: 460, textAlign: "center" }}>
          <Icon name="alert" size={26} style={{ color: "var(--rose)" }} />
          <div>Sonora could not start</div>
          <div style={{ fontFamily: "var(--font-ui)", fontSize: 12.5, letterSpacing: 0, textTransform: "none", color: "var(--muted)", userSelect: "text" }}>
            {fatal}
          </div>
          <button className="btn primary" onClick={() => void load()}>
            <Icon name="refresh" size={15} /> Try again
          </button>
        </div>
      </div>
    );
  }

  if (!boot) {
    return (
      <div className="loading-screen">
        <div className="loading-inner">
          <Icon name="logo" size={30} style={{ color: "var(--solar)" }} />
          Starting Sonora…
        </div>
      </div>
    );
  }

  if (view === "studio" && studioId) {
    return (
      <div style={{ height: "100%" }}>
        <StudioView
          id={studioId}
          onClose={() => {
            setView("library");
            void refresh();
          }}
          onSaved={refresh}
          onToast={toast}
        />
        <Toasts toasts={toasts} />
      </div>
    );
  }

  return (
    <div className="app">
      <Sidebar
        view={view}
        onNavigate={navigate}
        settings={boot.settings}
        wallpapers={boot.wallpapers}
        worker={boot.worker}
        audioStatus={audioStatus}
      />
      <main className="main">
        {view === "library" && (
          <LibraryView
            wallpapers={boot.wallpapers}
            settings={boot.settings}
            monitors={boot.monitors}
            worker={boot.worker}
            thumbTick={thumbTick}
            onRefresh={refresh}
            onApply={applyWallpaper}
            onAssign={assignMonitor}
            onOpenStudio={openStudio}
            onToast={toast}
          />
        )}
        {view === "audio" && (
          <AudioView settings={boot.settings} audioStatus={audioStatus} onAudioSettings={saveAudio} />
        )}
        {view === "settings" && (
          <SettingsView
            settings={boot.settings}
            monitors={boot.monitors}
            worker={boot.worker}
            audioStatus={audioStatus}
            dataDir={boot.data_dir}
            version={boot.version}
            autostartEnabled={boot.autostart_enabled}
            wallpaperCount={boot.wallpapers.length}
            onSettingsChange={saveSettings}
            onRefresh={refresh}
            onToast={toast}
          />
        )}
      </main>
      <Toasts toasts={toasts} />
    </div>
  );
}
