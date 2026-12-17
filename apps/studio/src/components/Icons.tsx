import type { CSSProperties, JSX } from "react";

export type IconName =
  | "logo"
  | "library"
  | "studio"
  | "audio"
  | "settings"
  | "play"
  | "pause"
  | "plus"
  | "trash"
  | "copy"
  | "download"
  | "upload"
  | "eye"
  | "eyeOff"
  | "undo"
  | "redo"
  | "save"
  | "check"
  | "alert"
  | "monitor"
  | "layers"
  | "sliders"
  | "code"
  | "clock"
  | "x"
  | "refresh"
  | "folder"
  | "sparkles"
  | "image"
  | "particles"
  | "shader"
  | "chevronRight"
  | "search"
  | "power"
  | "external"
  | "wave";

const PATHS: Record<IconName, JSX.Element> = {
  logo: (
    <>
      <circle cx="12" cy="12" r="2.4" fill="currentColor" stroke="none" />
      <path d="M12 4.2a7.8 7.8 0 0 1 7.8 7.8" />
      <path d="M12 19.8A7.8 7.8 0 0 1 4.2 12" />
      <path d="M12 7.4a4.6 4.6 0 0 1 4.6 4.6" />
      <path d="M12 16.6A4.6 4.6 0 0 1 7.4 12" />
    </>
  ),
  library: (
    <>
      <rect x="3.5" y="3.5" width="7" height="7" rx="1.8" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="1.8" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="1.8" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="1.8" />
    </>
  ),
  studio: (
    <>
      <circle cx="6" cy="7" r="2.2" />
      <circle cx="18" cy="6" r="2.2" />
      <circle cx="12" cy="17" r="2.2" />
      <path d="M8 7.6 10.4 15M15.9 7.2 13.6 15.4M8.2 6.6h7.6" />
    </>
  ),
  audio: (
    <>
      <path d="M4 10v4M8 6.5v11M12 4v16M16 7.5v9M20 10v4" />
    </>
  ),
  settings: (
    <>
      <circle cx="12" cy="12" r="3" />
      <path d="M12 2.8v2.4M12 18.8v2.4M2.8 12h2.4M18.8 12h2.4M5.5 5.5l1.7 1.7M16.8 16.8l1.7 1.7M18.5 5.5l-1.7 1.7M7.2 16.8l-1.7 1.7" />
    </>
  ),
  play: <path d="M7.5 5.2v13.6l11-6.8z" fill="currentColor" stroke="none" />,
  pause: (
    <>
      <rect x="6.5" y="5" width="3.6" height="14" rx="1" fill="currentColor" stroke="none" />
      <rect x="13.9" y="5" width="3.6" height="14" rx="1" fill="currentColor" stroke="none" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  trash: (
    <>
      <path d="M4.5 7h15M9.5 7V4.8h5V7M6.5 7l.9 12.2h9.2L17.5 7M10 10.5v5.5M14 10.5v5.5" />
    </>
  ),
  copy: (
    <>
      <rect x="8.5" y="8.5" width="11" height="11" rx="2" />
      <path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2" />
    </>
  ),
  download: <path d="M12 4v11M7.5 10.8 12 15.3l4.5-4.5M4.5 19.5h15" />,
  upload: <path d="M12 15.5v-11M7.5 8.7 12 4.2l4.5 4.5M4.5 19.5h15" />,
  eye: (
    <>
      <path d="M2.8 12S6.2 5.8 12 5.8 21.2 12 21.2 12 17.8 18.2 12 18.2 2.8 12 2.8 12Z" />
      <circle cx="12" cy="12" r="2.7" />
    </>
  ),
  eyeOff: (
    <>
      <path d="M4 4l16 16M9.8 6.2A9.6 9.6 0 0 1 12 5.8c5.8 0 9.2 6.2 9.2 6.2a16 16 0 0 1-2.6 3.3M6.3 7.6A15.6 15.6 0 0 0 2.8 12s3.4 6.2 9.2 6.2c1.2 0 2.3-.2 3.3-.6" />
    </>
  ),
  undo: <path d="M8.5 5.5 4.5 9.5l4 4M4.8 9.5h9.4a5 5 0 0 1 0 10h-3" />,
  redo: <path d="M15.5 5.5l4 4-4 4M19.2 9.5H9.8a5 5 0 0 0 0 10h3" />,
  save: (
    <>
      <path d="M5 4.5h11l3 3v12H5z" />
      <path d="M8 4.5v5h7v-5M8 19.5v-6h8v6" />
    </>
  ),
  check: <path d="M5 12.5l4.5 4.5L19 7.5" />,
  alert: (
    <>
      <path d="M12 3.8 21 19.5H3z" />
      <path d="M12 9.5v4.5M12 16.8v.4" />
    </>
  ),
  monitor: (
    <>
      <rect x="3" y="4.5" width="18" height="12" rx="2" />
      <path d="M8.5 20h7M12 16.5V20" />
    </>
  ),
  layers: (
    <>
      <path d="M12 3.5 21 8l-9 4.5L3 8z" />
      <path d="M4.5 12.2 12 16l7.5-3.8M4.5 16 12 19.8l7.5-3.8" />
    </>
  ),
  sliders: (
    <>
      <path d="M5 6.5h14M5 12h14M5 17.5h14" />
      <circle cx="9" cy="6.5" r="2" fill="var(--panel, #16141e)" />
      <circle cx="15" cy="12" r="2" fill="var(--panel, #16141e)" />
      <circle cx="8" cy="17.5" r="2" fill="var(--panel, #16141e)" />
    </>
  ),
  code: <path d="M8.5 7 3.8 12l4.7 5M15.5 7l4.7 5-4.7 5M13.5 4.8l-3 14.4" />,
  clock: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7.5V12l3 2" />
    </>
  ),
  x: <path d="M6 6l12 12M18 6 6 18" />,
  refresh: <path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4h-4" />,
  folder: <path d="M3.5 6.5a2 2 0 0 1 2-2h4l2 2.2h7a2 2 0 0 1 2 2v8.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z" />,
  sparkles: (
    <>
      <path d="M11 3.5 12.8 8l4.5 1.8-4.5 1.8L11 16l-1.8-4.4L4.7 9.8 9.2 8z" />
      <path d="M18.2 14.5l.9 2.2 2.2.9-2.2.9-.9 2.2-.9-2.2-2.2-.9 2.2-.9z" />
    </>
  ),
  image: (
    <>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.2" />
      <circle cx="8.6" cy="9.4" r="1.6" />
      <path d="M4.5 17l4.8-4.6 3.4 3.2 2.6-2.4 4.2 3.8" />
    </>
  ),
  particles: (
    <>
      <circle cx="6" cy="7" r="1.4" fill="currentColor" stroke="none" />
      <circle cx="12.5" cy="5.5" r="1" fill="currentColor" stroke="none" />
      <circle cx="17.5" cy="9" r="1.6" fill="currentColor" stroke="none" />
      <circle cx="9" cy="13" r="1.8" fill="currentColor" stroke="none" />
      <circle cx="15" cy="15.5" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="6.5" cy="18" r="1" fill="currentColor" stroke="none" />
      <circle cx="19" cy="18.5" r="1.3" fill="currentColor" stroke="none" />
    </>
  ),
  shader: (
    <>
      <path d="M12 3.5c3.2 3.4 5.8 6.2 5.8 9.6a5.8 5.8 0 0 1-11.6 0c0-3.4 2.6-6.2 5.8-9.6Z" />
      <path d="M9.5 13.5a2.6 2.6 0 0 0 2.5 2.6" />
    </>
  ),
  chevronRight: <path d="M9.5 5.5 16 12l-6.5 6.5" />,
  search: (
    <>
      <circle cx="10.8" cy="10.8" r="6.3" />
      <path d="M15.5 15.5 20 20" />
    </>
  ),
  power: <path d="M12 3.5v8M7 6.3a7.5 7.5 0 1 0 10 0" />,
  external: <path d="M13.5 5H19v5.5M19 5l-8 8M17 13.5v4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 5 17.5v-9A1.5 1.5 0 0 1 6.5 7h4" />,
  wave: <path d="M2.5 12c2-5 4-5 6 0s4 5 6 0 4-5 6 0" />,
};

export function Icon({
  name,
  size = 18,
  style,
  className,
}: {
  name: IconName;
  size?: number;
  style?: CSSProperties;
  className?: string;
}) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      style={style}
      className={className}
      aria-hidden="true"
    >
      {PATHS[name]}
    </svg>
  );
}
