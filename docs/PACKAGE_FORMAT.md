# Wallpaper package format (`.sonora`)

A `.sonora` package is a ZIP archive containing one manifest and optional image
assets. It is the only format Sonora imports and exports.

```
my-wallpaper.sonora
├── wallpaper.json          # WallpaperDoc manifest (UTF-8 JSON)
└── assets/
    ├── backdrop.png        # images referenced by image layers
    └── overlay.jpg
```

## Limits

| Limit | Value |
| --- | --- |
| Package size | 64 MiB |
| Archive entries | 64 |
| Manifest size | 4 MiB |
| Single image asset | 16 MiB |
| Shader source | 48 KiB |
| Layers | 1–16 |
| Parameters | 32 |
| Graph nodes | 256 |
| Graph edges | `max(16, nodes × 4)` |
| Timeline tracks | 32, up to 256 keyframes each |
| Timeline duration | 1–600 seconds |
| Particles per layer | 8–4096 |
| Tags | 8 tags, up to 24 characters each |

## Archive rules

- `wallpaper.json` must exist exactly once at the archive root.
- Only `assets/<name>` entries are allowed besides the manifest. Any other
  entry (for example `run.exe` or `readme.txt`) rejects the package.
- Asset names must be relative, must not contain `..`, `\`, `:` or start with
  `/`, and must end in `.png`, `.jpg` or `.jpeg`.
- Every image layer's `asset` must have a matching file in `assets/`.
- Unreferenced assets are ignored on import and never written on export.
- Packages without an audio-driven output are rejected on both export and
  import (see [Audio reactivity](#audio-reactivity)).

## Manifest: `wallpaper.json`

```json
{
  "format": "sonora.wallpaper",
  "format_version": 1,
  "id": "midnight-pulse",
  "name": "Midnight Pulse",
  "version": "1.0.0",
  "author": "You",
  "description": "A bass-driven radial bloom with drifting dust.",
  "tags": ["dark", "bass", "particles"],
  "accent": "#f4b860",
  "parameters": [
    {
      "key": "primary",
      "label": "Primary colour",
      "description": null,
      "spec": { "type": "color", "default": "#ff7a59" }
    },
    {
      "key": "intensity",
      "label": "Intensity",
      "description": null,
      "spec": { "type": "number", "default": 0.6, "min": 0.0, "max": 2.0, "step": 0.01 }
    }
  ],
  "graph": {
    "nodes": [
      { "id": "bass", "kind": "audio.bass", "label": "Bass", "x": 40, "y": 40, "params": {} },
      { "id": "int_out", "kind": "math.map_range", "label": "Intensity", "x": 320, "y": 40,
        "params": { "in_min": 0.0, "in_max": 1.0, "out_min": 0.35, "out_max": 1.6, "clamp": 1 } }
    ],
    "edges": [
      { "id": "e1", "from": "bass", "to": "int_out", "input": "a" }
    ],
    "outputs": [
      { "id": "o1", "slot": "layer:main:intensity", "label": "main · intensity", "default": 0.6, "node": "int_out" }
    ]
  },
  "layers": [
    {
      "id": "main",
      "name": "Main shader",
      "visible": true,
      "blend": "alpha",
      "transform": { "x": 0.0, "y": 0.0, "scale": 1.0, "rotation": 0.0, "opacity": 1.0 },
      "palette": ["#090b16", "param:primary", "#7de3d4", "#f6c453"],
      "kind": { "type": "shader", "source": "@fragment\nfn fs_main(...) { ... }" }
    }
  ],
  "post": {
    "bloom": 0.7,
    "bloom_threshold": 0.55,
    "exposure": 1.0,
    "vignette": 0.3,
    "grain": 0.03,
    "chromatic": 0.06,
    "saturation": 1.05,
    "contrast": 1.0
  },
  "timeline": {
    "duration": 12.0,
    "tracks": [
      {
        "id": "t1",
        "target": "layer:main:scale",
        "label": "main · scale",
        "keys": [{ "t": 0.0, "value": 1.0 }, { "t": 6.0, "value": 1.06 }, { "t": 12.0, "value": 1.0 }]
      }
    ]
  }
}
```

## Field rules

### Identity

- `format` must be `"sonora.wallpaper"` and `format_version` must be `1`.
- `id`: 2–64 characters, lowercase letters, digits, `-` or `_`, starting with
  a letter or digit. Built-in ids (`bass-bloom`, `spectrum-tide`,
  `aether-dust`, `neon-lattice`, `lumen-ripple`) are reserved.
- `name`: 1–80 characters. `author`: up to 60. `description`: up to 600.
- `accent`: `#rgb` or `#rrggbb`.
- `tags`: at most 8, each up to 24 characters.

### Parameters

Each parameter has a unique `key` (lowercase letters, digits, `_`), a `label`
of 1–48 characters and a `spec`:

| Type | Fields |
| --- | --- |
| `number` | `default`, `min`, `max`, `step` (finite; `min ≤ default ≤ max`; `step > 0`) |
| `color` | `default` hex colour |
| `boolean` | `default` true/false |
| `select` | `default`, `options` (1–10 non-empty strings, default must be listed) |

### Layers

- `id` uses the same id rules as the wallpaper id and must be unique.
- `name`: 1–48 characters. `blend`: `alpha`, `additive` or `screen`.
- `transform`: `x`, `y`, `rotation` finite; `scale` 0.05–8.0; `opacity` 0–1.
- `palette`: exactly four colour specs. A colour spec is either a hex colour
  (`#rgb` / `#rrggbb`) or `param:<key>` referring to a colour parameter.
- `kind` is one of:
  - `{ "type": "shader", "source": "..." }` — WGSL validated with the Sonora
    prelude; must define `fs_main`.
  - `{ "type": "particles", "count": 8..4096, "color_a": spec, "color_b": spec,
    "speed": 0..8, "size": 0.05..8, "drift": -4..4, "turbulence": 0..8 }`.
  - `{ "type": "image", "asset": "name.png" }` — relative asset name.

### Post effects

| Field | Range | Default |
| --- | --- | --- |
| `bloom` | 0–3 | 0.7 |
| `bloom_threshold` | 0–2 | 0.55 |
| `exposure` | 0.05–6 | 1.0 |
| `vignette` | 0–1 | 0.3 |
| `grain` | 0–0.5 | 0.03 |
| `chromatic` | 0–1 | 0.06 |
| `saturation` | 0–2.5 | 1.05 |
| `contrast` | 0.2–3 | 1.0 |

### Graph

- Node and edge ids follow the id rules and must be unique.
- Node `kind` must be a known node (see [WALLPAPER_SDK.md](WALLPAPER_SDK.md)).
- Edges reference existing nodes, target an input that exists on the target
  node (`a`, `b` or `t`), never self-connect, and each `(to, input)` pair may
  have at most one incoming wire. Cycles are rejected.
- Outputs have unique ids and slots. Slots are `layer:<layer-id>:<slot>` or
  `post:<slot>`; layer slots are `intensity`, `speed`, `pulse`, `energy`,
  `hue`, `glow`, `warp`, `reveal`; post slots are `bloom`, `vignette`,
  `exposure`, `grain`, `chromatic`, `saturation`. `node` is a node id or `null`
  (use `default`).

### Timeline

- `duration`: 1–600 seconds.
- Track ids are non-empty and unique; targets are unique and must be
  `layer:<layer-id>:<x|y|scale|rotation|opacity>` or
  `post:<bloom|vignette|exposure|grain|chromatic|saturation>`.
- Each track has 1–256 keyframes with finite `t` inside `0..duration` and a
  finite `value`.

## Audio reactivity

A wallpaper is exportable/importable only when at least one graph output is
bound to a node that reaches an `audio.*` node through incoming edges (directly
or through math nodes). This guarantees every distributed wallpaper reacts to
music. The Studio shows a **No audio link** badge and blocks export until this
is true.

## Import and export behaviour

- **Export** validates the document, checks reactivity, packs
  `wallpaper.json` plus referenced assets, and writes
  `%APPDATA%\Sonora\exports\<id>-<version>.sonora`.
- **Import** validates the archive limits and paths, parses and validates the
  manifest, checks reactivity, and stores the wallpaper under a unique id
  (collisions get `-2`, `-3`, …). Built-in ids are never overwritten.
- Imported wallpapers are ordinary user wallpapers: editable, assignable to
  monitors and exportable again.

## Versioning

`format_version` is `1`. Future format changes that break compatibility will
increment it; readers reject unknown versions with a clear validation error.
