import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  CATEGORY_COLOR,
  NODE_BY_KIND,
  NODE_CATALOG,
  defaultNodeParams,
  type NodeSpec,
} from "../nodeCatalog";
import type { PreviewFrame, WallpaperDoc } from "../types";
import { Icon } from "./Icons";

const NODE_W = 196;
const HEADER_H = 34;
const ROW_H = 24;
const BODY_TOP = 8;
const FIRST_ROW_CENTER = HEADER_H + BODY_TOP + ROW_H / 2;

function inputY(index: number) {
  return FIRST_ROW_CENTER + index * ROW_H;
}

function nodeHeight(spec: NodeSpec | undefined, inputs: number) {
  return HEADER_H + BODY_TOP + Math.max(inputs, 1) * ROW_H + BODY_TOP;
}

function wirePath(x1: number, y1: number, x2: number, y2: number) {
  const dx = Math.min(170, Math.max(42, Math.abs(x2 - x1) * 0.55));
  return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
}

function formatValue(v: number | undefined) {
  if (v === undefined || !Number.isFinite(v)) return "—";
  if (Math.abs(v) >= 100) return v.toFixed(0);
  return v.toFixed(2);
}

interface View {
  x: number;
  y: number;
  k: number;
}

type Interaction =
  | { type: "pan"; startX: number; startY: number; viewX: number; viewY: number }
  | { type: "node"; id: string; startX: number; startY: number; nodeX: number; nodeY: number }
  | { type: "wire"; from: string };

interface Props {
  doc: WallpaperDoc;
  selectedNodeId: string | null;
  selectedEdgeId: string | null;
  onSelectNode: (id: string | null) => void;
  onSelectEdge: (id: string | null) => void;
  mutate: (fn: (draft: WallpaperDoc) => void, coalesceKey?: string) => void;
  frame: PreviewFrame | null;
}

export function NodeEditor({
  doc,
  selectedNodeId,
  selectedEdgeId,
  onSelectNode,
  onSelectEdge,
  mutate,
  frame,
}: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>({ x: 60, y: 60, k: 0.9 });
  const viewRef = useRef(view);
  viewRef.current = view;
  const [pending, setPending] = useState<{ from: string; x: number; y: number } | null>(null);
  const pendingRef = useRef<{ from: string; x: number; y: number } | null>(null);
  pendingRef.current = pending;
  const interaction = useRef<Interaction | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [panning, setPanning] = useState(false);

  const nodeMap = useMemo(() => {
    const m = new Map<string, (typeof doc.graph.nodes)[number]>();
    for (const n of doc.graph.nodes) m.set(n.id, n);
    return m;
  }, [doc.graph.nodes]);

  const fitView = useCallback(() => {
    const el = containerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const nodes = doc.graph.nodes;
    if (nodes.length === 0) {
      setView({ x: 80, y: 80, k: 1 });
      return;
    }
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const n of nodes) {
      const spec = NODE_BY_KIND[n.kind];
      const h = nodeHeight(spec, spec?.inputs.length ?? 0);
      minX = Math.min(minX, n.x);
      minY = Math.min(minY, n.y);
      maxX = Math.max(maxX, n.x + NODE_W);
      maxY = Math.max(maxY, n.y + h);
    }
    const bw = Math.max(1, maxX - minX);
    const bh = Math.max(1, maxY - minY);
    const k = Math.min(1.05, Math.max(0.32, Math.min((rect.width - 70) / bw, (rect.height - 70) / bh)));
    setView({
      x: (rect.width - bw * k) / 2 - minX * k,
      y: (rect.height - bh * k) / 2 - minY * k,
      k,
    });
  }, [doc.graph.nodes]);

  // Fit the graph when a different wallpaper is opened.
  useEffect(() => {
    const id = requestAnimationFrame(fitView);
    return () => cancelAnimationFrame(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc.id]);

  const toWorld = useCallback((clientX: number, clientY: number) => {
    const rect = containerRef.current?.getBoundingClientRect();
    const v = viewRef.current;
    if (!rect) return { x: 0, y: 0 };
    return { x: (clientX - rect.left - v.x) / v.k, y: (clientY - rect.top - v.y) / v.k };
  }, []);

  const connect = useCallback(
    (from: string, to: string, input: string) => {
      if (from === to) return;
      mutate((d) => {
        d.graph.edges = d.graph.edges.filter((e) => !(e.to === to && e.input === input));
        const used = new Set(d.graph.edges.map((e) => e.id));
        let n = d.graph.edges.length + 1;
        while (used.has(`e${n}`)) n += 1;
        d.graph.edges.push({ id: `e${n}`, from, to, input });
      });
    },
    [mutate],
  );

  const deleteNode = useCallback(
    (id: string) => {
      mutate((d) => {
        d.graph.nodes = d.graph.nodes.filter((n) => n.id !== id);
        d.graph.edges = d.graph.edges.filter((e) => e.from !== id && e.to !== id);
        for (const o of d.graph.outputs) {
          if (o.node === id) o.node = null;
        }
      });
      onSelectNode(null);
    },
    [mutate, onSelectNode],
  );

  const deleteEdge = useCallback(
    (id: string) => {
      mutate((d) => {
        d.graph.edges = d.graph.edges.filter((e) => e.id !== id);
      });
      onSelectEdge(null);
    },
    [mutate, onSelectEdge],
  );

  // Global pointer handling for pan, node drag and wire dragging.
  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      const it = interaction.current;
      if (!it) return;
      if (it.type === "pan") {
        setView((v) => ({ ...v, x: it.viewX + (e.clientX - it.startX), y: it.viewY + (e.clientY - it.startY) }));
      } else if (it.type === "node") {
        const k = viewRef.current.k;
        const nx = it.nodeX + (e.clientX - it.startX) / k;
        const ny = it.nodeY + (e.clientY - it.startY) / k;
        mutate((d) => {
          const node = d.graph.nodes.find((n) => n.id === it.id);
          if (node) {
            node.x = Math.round(nx * 10) / 10;
            node.y = Math.round(ny * 10) / 10;
          }
        }, `move-${it.id}`);
      } else if (it.type === "wire") {
        const p = toWorld(e.clientX, e.clientY);
        setPending({ from: it.from, x: p.x, y: p.y });
      }
    };
    const onUp = () => {
      const it = interaction.current;
      interaction.current = null;
      setPanning(false);
      if (it?.type === "wire") {
        setPending(null);
      }
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [mutate, toWorld]);

  // Wheel zoom (non-passive so the page does not scroll).
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const cx = e.clientX - rect.left;
      const cy = e.clientY - rect.top;
      setView((v) => {
        const k = Math.min(2.4, Math.max(0.3, v.k * Math.exp(-e.deltaY * 0.0012)));
        const wx = (cx - v.x) / v.k;
        const wy = (cy - v.y) / v.k;
        return { k, x: cx - wx * k, y: cy - wy * k };
      });
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  // Delete / Escape shortcuts while the graph is in use.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const typing =
        !!target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);
      if (e.key === "Escape") {
        if (paletteOpen) {
          setPaletteOpen(false);
          return;
        }
        if (pendingRef.current) {
          interaction.current = null;
          setPending(null);
          return;
        }
        onSelectNode(null);
        onSelectEdge(null);
        return;
      }
      if (typing) return;
      if (e.key === "Delete" || e.key === "Backspace") {
        if (selectedEdgeId) {
          e.preventDefault();
          deleteEdge(selectedEdgeId);
        } else if (selectedNodeId) {
          e.preventDefault();
          deleteNode(selectedNodeId);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [paletteOpen, selectedEdgeId, selectedNodeId, deleteEdge, deleteNode, onSelectEdge, onSelectNode]);

  const addNode = (kind: string) => {
    const spec = NODE_BY_KIND[kind];
    if (!spec) return;
    const rect = containerRef.current?.getBoundingClientRect();
    const v = viewRef.current;
    const cx = rect ? rect.width / 2 : 400;
    const cy = rect ? rect.height / 2 : 260;
    const wx = (cx - v.x) / v.k - NODE_W / 2 + (Math.random() * 40 - 20);
    const wy = (cy - v.y) / v.k - 40 + (Math.random() * 30 - 15);
    const params = defaultNodeParams(kind);
    if (kind === "param") {
      const firstNumeric = doc.parameters.find((p) => p.spec.type === "number");
      params.key = firstNumeric ? firstNumeric.key : "";
    }
    let id = "";
    mutate((d) => {
      const used = new Set(d.graph.nodes.map((n) => n.id));
      let n = d.graph.nodes.length + 1;
      while (used.has(`n${n}`)) n += 1;
      id = `n${n}`;
      d.graph.nodes.push({
        id,
        kind,
        label: spec.title,
        x: Math.round(wx),
        y: Math.round(wy),
        params,
      });
    });
    onSelectEdge(null);
    onSelectNode(id);
    setPaletteOpen(false);
    setSearch("");
  };

  const filteredCatalog = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return NODE_CATALOG;
    return NODE_CATALOG.filter(
      (n) =>
        n.title.toLowerCase().includes(q) ||
        n.kind.toLowerCase().includes(q) ||
        n.summary.toLowerCase().includes(q),
    );
  }, [search]);

  const categories: ("Audio" | "Sources" | "Math")[] = ["Audio", "Sources", "Math"];

  return (
    <div
      ref={containerRef}
      className={`node-editor ${panning ? "panning" : ""}`}
      onMouseDown={(e) => {
        if (e.target !== e.currentTarget) return;
        setPaletteOpen(false);
        onSelectNode(null);
        onSelectEdge(null);
        interaction.current = {
          type: "pan",
          startX: e.clientX,
          startY: e.clientY,
          viewX: view.x,
          viewY: view.y,
        };
        setPanning(true);
      }}
    >
      <div className="node-toolbar">
        <button
          className="btn small primary"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={() => setPaletteOpen((v) => !v)}
        >
          <Icon name="plus" size={13} /> Add node
        </button>
        <button className="btn small" onMouseDown={(e) => e.stopPropagation()} onClick={fitView}>
          Fit view
        </button>
        <span className="pill">{Math.round(view.k * 100)}%</span>
      </div>

      {paletteOpen && (
        <div className="node-palette" onMouseDown={(e) => e.stopPropagation()}>
          <input
            className="input np-search"
            autoFocus
            placeholder="Search nodes…"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
          {categories.map((cat) => {
            const items = filteredCatalog.filter((n) => n.category === cat);
            if (items.length === 0) return null;
            return (
              <div key={cat}>
                <div className="np-cat" style={{ color: CATEGORY_COLOR[cat] }}>
                  {cat}
                </div>
                {items.map((n) => (
                  <button key={n.kind} className="np-item" onClick={() => addNode(n.kind)}>
                    <span className="gnode-dot" style={{ background: CATEGORY_COLOR[n.category] }} />
                    <span style={{ minWidth: 0 }}>
                      <div className="np-title">{n.title}</div>
                      <div className="np-sum">{n.summary}</div>
                    </span>
                  </button>
                ))}
              </div>
            );
          })}
          {filteredCatalog.length === 0 && <div className="empty-note">No nodes match “{search}”.</div>}
        </div>
      )}

      <div
        className="node-world"
        style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})` }}
      >
        <svg className="node-wires">
          {doc.graph.edges.map((edge) => {
            const from = nodeMap.get(edge.from);
            const to = nodeMap.get(edge.to);
            if (!from || !to) return null;
            const spec = NODE_BY_KIND[to.kind];
            const idx = spec ? spec.inputs.findIndex((i) => i.name === edge.input) : -1;
            if (idx < 0) return null;
            const d = wirePath(from.x + NODE_W, from.y + FIRST_ROW_CENTER, to.x, to.y + inputY(idx));
            return (
              <path
                key={edge.id}
                d={d}
                className={`wire ${selectedEdgeId === edge.id ? "selected" : ""}`}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  onSelectNode(null);
                  onSelectEdge(edge.id);
                }}
              />
            );
          })}
          {pending &&
            (() => {
              const from = nodeMap.get(pending.from);
              if (!from) return null;
              return (
                <path
                  className="wire pending"
                  d={wirePath(from.x + NODE_W, from.y + FIRST_ROW_CENTER, pending.x, pending.y)}
                />
              );
            })()}
        </svg>

        {doc.graph.nodes.map((node) => {
          const spec = NODE_BY_KIND[node.kind];
          const inputs = spec?.inputs ?? [];
          const h = nodeHeight(spec, inputs.length);
          const color = spec ? CATEGORY_COLOR[spec.category] : "var(--faint)";
          const selected = selectedNodeId === node.id;
          const value = frame?.node_values[node.id];
          const outConnected =
            doc.graph.edges.some((e) => e.from === node.id) ||
            doc.graph.outputs.some((o) => o.node === node.id);
          return (
            <div
              key={node.id}
              className={`gnode ${selected ? "selected" : ""}`}
              style={{ left: node.x, top: node.y, width: NODE_W, height: h }}
              onMouseDown={(e) => {
                e.stopPropagation();
                onSelectEdge(null);
                onSelectNode(node.id);
              }}
            >
              <div
                className="gnode-head"
                onMouseDown={(e) => {
                  if (e.button !== 0) return;
                  e.stopPropagation();
                  onSelectEdge(null);
                  onSelectNode(node.id);
                  interaction.current = {
                    type: "node",
                    id: node.id,
                    startX: e.clientX,
                    startY: e.clientY,
                    nodeX: node.x,
                    nodeY: node.y,
                  };
                }}
              >
                <span className="gnode-dot" style={{ background: color }} />
                <span className="gnode-title" title={node.label || spec?.title || node.kind}>
                  {node.label || spec?.title || node.kind}
                </span>
                <span className="port-value" title="Live value">
                  {formatValue(value)}
                </span>
              </div>
              <div className="gnode-body">
                {inputs.length === 0 ? (
                  <div className="gnode-row">
                    <span className="port-label" style={{ color: "var(--faint)", fontFamily: "var(--font-mono)", fontSize: 9.5 }}>
                      {node.kind}
                    </span>
                  </div>
                ) : (
                  inputs.map((input, i) => {
                    const connected = doc.graph.edges.some((e) => e.to === node.id && e.input === input.name);
                    return (
                      <div className="gnode-row" key={input.name} style={{ height: ROW_H }}>
                        <span
                          className={`socket in ${connected ? "connected" : ""}`}
                          style={{ color: "var(--solar)" }}
                          onMouseDown={(e) => e.stopPropagation()}
                          onMouseUp={(e) => {
                            e.stopPropagation();
                            const p = pendingRef.current;
                            if (p) {
                              connect(p.from, node.id, input.name);
                              interaction.current = null;
                              setPending(null);
                            }
                          }}
                          title={`Input ${input.label}`}
                        />
                        <span className="port-label">{input.label}</span>
                      </div>
                    );
                  })
                )}
              </div>
              <span
                className={`socket out ${outConnected ? "connected" : ""}`}
                style={{ top: FIRST_ROW_CENTER, color: "var(--solar)" }}
                title="Output — drag to an input"
                onMouseDown={(e) => {
                  if (e.button !== 0) return;
                  e.stopPropagation();
                  e.preventDefault();
                  onSelectEdge(null);
                  onSelectNode(node.id);
                  interaction.current = { type: "wire", from: node.id };
                  const p = toWorld(e.clientX, e.clientY);
                  setPending({ from: node.id, x: p.x, y: p.y });
                }}
              />
            </div>
          );
        })}
      </div>

      <div className="node-hint">
        Drag sockets to wire · Scroll to zoom · Drag background to pan · Del removes selection
      </div>
    </div>
  );
}
