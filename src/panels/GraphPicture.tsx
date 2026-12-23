// 「グラフ」のタブの絵（Phase 49）。頂点はドラッグで動かせ、スクロールで拡大・縮小し、何もないところのドラッグで全体が動く。
// 置き方が変わったとき（別のグラフ・根の変更など）は、呼ぶ側が key を変えて作り直す
import { memo, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { MARGIN, NODE_RADIUS, type Point } from "./graphLayout";
import type { Graph } from "./graphText";

// 全体を表示するとき、小さいグラフでも、これより大きくはしない（1 なら、頂点の数字がアプリの文字と同じ大きさ）
const MAX_FIT_SCALE = 1.4;
const MAX_SCALE = 8;
// 同じ 2 頂点を結ぶ辺どうしの間隔
const BEND = 26;
// 色で分ける連結成分の数。4 色と、塗りつぶすかどうかの組み合わせ（App.css の .graph-group-*）
const COLORS = 4;

type DrawnEdge = { path: string; label: string | null; at: Point };
// 画面の位置 = 図の位置 × scale + (x, y)
type View = { scale: number; x: number; y: number };
type Size = { width: number; height: number };

// 辺の線。同じ 2 頂点の間に何本もあるときは、曲げて分ける。自己ループは、頂点の上に輪を描く
function drawEdges(graph: Graph, points: Point[]): DrawnEdge[] {
  const key = (from: number, to: number) => `${Math.min(from, to)} ${Math.max(from, to)}`;
  const totals = new Map<string, number>();
  for (const { from, to } of graph.edges) {
    totals.set(key(from, to), (totals.get(key(from, to)) ?? 0) + 1);
  }
  const used = new Map<string, number>();
  return graph.edges.map(({ from, to, label }) => {
    const pair = key(from, to);
    const order = used.get(pair) ?? 0;
    used.set(pair, order + 1);
    const a = points[from];
    const b = points[to];
    if (from === to) {
      const size = 24 + order * 10;
      const side = NODE_RADIUS * 0.6;
      const top = NODE_RADIUS * 0.8;
      return {
        path: `M${a.x - side},${a.y - top} C${a.x - size},${a.y - top - size} ${a.x + size},${a.y - top - size} ${a.x + side},${a.y - top}`,
        label,
        at: { x: a.x, y: a.y - top - size * 0.75 },
      };
    }
    const bend = (order - ((totals.get(pair) ?? 1) - 1) / 2) * BEND;
    // 曲げる側は、番号の小さいほうから見て決める（逆向きの辺と重ならないように）
    const sign = from < to ? 1 : -1;
    const length = Math.hypot(b.x - a.x, b.y - a.y) || 1;
    const normal = { x: (-(b.y - a.y) / length) * sign, y: ((b.x - a.x) / length) * sign };
    const middle = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
    const control = { x: middle.x + normal.x * bend * 2, y: middle.y + normal.y * bend * 2 };
    // 両端は、頂点の円の縁で止める（矢印が隠れないように）
    const edgeOf = (p: Point) => {
      const d = Math.hypot(control.x - p.x, control.y - p.y) || 1;
      return { x: p.x + ((control.x - p.x) / d) * NODE_RADIUS, y: p.y + ((control.y - p.y) / d) * NODE_RADIUS };
    };
    const start = edgeOf(a);
    const end = edgeOf(b);
    return {
      path: `M${start.x},${start.y} Q${control.x},${control.y} ${end.x},${end.y}`,
      label,
      at: { x: middle.x + normal.x * bend, y: middle.y + normal.y * bend },
    };
  });
}

// 全体が収まる大きさで、中央に置く
function fitView(points: Point[], edges: DrawnEdge[], size: Size): View {
  const xs = points.map((p) => p.x);
  // 自己ループの輪と重みは、頂点より上に出る
  const tops = [...points.map((p) => p.y - MARGIN), ...edges.map((edge) => edge.at.y - 14)];
  const left = Math.min(...xs) - MARGIN;
  const right = Math.max(...xs) + MARGIN;
  const top = Math.min(...tops);
  const bottom = Math.max(...points.map((p) => p.y)) + MARGIN;
  const scale = Math.min(size.width / (right - left), size.height / (bottom - top), MAX_FIT_SCALE);
  return {
    scale,
    x: (size.width - (left + right) * scale) / 2,
    y: (size.height - (top + bottom) * scale) / 2,
  };
}

// 画面の (x, y) にあるものを動かさずに、factor 倍にする
function zoomAt(view: View, factor: number, x: number, y: number, min: number): View {
  const scale = Math.min(MAX_SCALE, Math.max(min, view.scale * factor));
  const ratio = scale / view.scale;
  return { scale, x: x - (x - view.x) * ratio, y: y - (y - view.y) * ratio };
}

// 頂点と辺。全体を動かす・拡大するだけのときは、描き直さない
const Drawing = memo(function Drawing({
  graph,
  points,
  edges,
  groups,
  colored,
  marked,
  arrow,
}: {
  graph: Graph;
  points: Point[];
  edges: DrawnEdge[];
  groups: number[][];
  colored: boolean;
  marked?: ReadonlySet<number>;
  // 矢印の印の id
  arrow: string;
}) {
  // 頂点ごとの、色の class と、マウスを乗せたときの説明
  const looks = useMemo(() => {
    const result = new Array<{ group: string; title: string }>(graph.count);
    [...groups]
      .sort((a, b) => b.length - a.length)
      .forEach((members, i) => {
        const group =
          i >= COLORS * 2 ? " graph-group-rest" : ` graph-group-${i}${i >= COLORS ? " graph-group-filled" : ""}`;
        for (const v of members) {
          result[v] = { group, title: `頂点 ${v + graph.base}（${members.length} 頂点の連結成分）` };
        }
      });
    return result;
  }, [graph, groups]);
  return (
    <>
      {edges.map((edge, i) => (
        <path key={i} className="graph-edge" d={edge.path} markerEnd={graph.directed ? `url(#${arrow})` : undefined} />
      ))}
      {points.map((p, i) => (
        <g key={i} className={`graph-vertex${colored ? looks[i].group : ""}${marked?.has(i) ? " trace-marked" : ""}`} data-vertex={i}>
          <title>{looks[i].title}</title>
          <circle className="graph-node" cx={p.x} cy={p.y} r={NODE_RADIUS} />
          <text className="graph-node-label" x={p.x} y={p.y} dominantBaseline="central" textAnchor="middle">
            {i + graph.base}
          </text>
        </g>
      ))}
      {edges.map(
        (edge, i) =>
          edge.label !== null && (
            <text
              key={i}
              className="graph-edge-label"
              x={edge.at.x}
              y={edge.at.y}
              dominantBaseline="central"
              textAnchor="middle"
            >
              {edge.label}
            </text>
          ),
      )}
    </>
  );
});

function GraphPicture({
  graph,
  groups,
  place,
  colored,
  marked,
  pinchOnly = false,
}: {
  graph: Graph;
  // 連結成分
  groups: number[][];
  // 頂点の初めの置き方
  place: () => Point[];
  colored: boolean;
  // 目立たせる頂点（「移り変わり」のタブの、変わったもの。D-291）
  marked?: ReadonlySet<number>;
  // ふつうのスクロールでは拡大しない（スクロールする欄の中に置くとき）。ピンチと ⌘ ＋スクロールは拡大する
  pinchOnly?: boolean;
}) {
  // 1 つの画面にいくつも描くので、矢印の印の id を分ける
  const arrow = `graph-arrow-${useId().replace(/[^\w-]/g, "")}`;
  const [initial] = useState(place);
  const [points, setPoints] = useState(initial);
  const edges = useMemo(() => drawEdges(graph, points), [graph, points]);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [size, setSize] = useState<Size | null>(null);
  // 利用者が決めた大きさと位置。null なら、全体が収まるように、欄の大きさに合わせる
  const [view, setView] = useState<View | null>(null);
  const fitted = useMemo(() => (size ? fitView(points, edges, size) : null), [points, edges, size]);
  const current = view ?? fitted;
  const currentRef = useRef(current);
  currentRef.current = current;
  // いちばん小さくできる大きさ。全体が収まる大きさの半分か、0.2
  const minScale = Math.min(0.2, (fitted?.scale ?? 1) / 2);
  const minScaleRef = useRef(minScale);
  minScaleRef.current = minScale;

  useLayoutEffect(() => {
    const svg = svgRef.current;
    if (!svg) {
      return;
    }
    const measure = () => {
      const { width, height } = svg.getBoundingClientRect();
      // タブが隠れている間は 0 になる。戻ったときに使うので、前の大きさを残す
      if (width > 0 && height > 0) {
        setSize({ width, height });
      }
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(svg);
    return () => observer.disconnect();
  }, []);

  const zoom = (factor: number, x: number, y: number) =>
    setView((value) => {
      const from = value ?? currentRef.current;
      return from && zoomAt(from, factor, x, y, minScaleRef.current);
    });
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;
  useEffect(() => {
    const svg = svgRef.current;
    // React の onWheel は preventDefault できないので、自分で付ける
    const onWheel = (event: WheelEvent) => {
      if (pinchOnly && !event.ctrlKey && !event.metaKey) {
        return;
      }
      event.preventDefault();
      const box = event.currentTarget instanceof Element ? event.currentTarget.getBoundingClientRect() : null;
      // 1 行ずつ送るマウスは、行を画素に直す。トラックパッドのピンチ（ctrlKey が付く）は、動く量が小さい
      const delta = event.deltaY * (event.deltaMode === 1 ? 16 : 1);
      const factor = Math.exp(-delta * (event.ctrlKey ? 0.01 : 0.002));
      zoomRef.current(factor, event.clientX - (box?.left ?? 0), event.clientY - (box?.top ?? 0));
    };
    svg?.addEventListener("wheel", onWheel, { passive: false });
    return () => svg?.removeEventListener("wheel", onWheel);
  }, [pinchOnly]);

  // ドラッグしているもの。vertex が null なら、全体
  const dragRef = useRef<{ vertex: number | null; x: number; y: number } | null>(null);
  function startDrag(event: PointerEvent<SVGSVGElement>) {
    if (event.button !== 0) {
      return;
    }
    const target = event.target instanceof Element ? event.target.closest("[data-vertex]") : null;
    const vertex = target?.getAttribute("data-vertex") ?? null;
    dragRef.current = { vertex: vertex === null ? null : Number(vertex), x: event.clientX, y: event.clientY };
    event.currentTarget.setPointerCapture(event.pointerId);
  }
  function drag(event: PointerEvent<SVGSVGElement>) {
    const held = dragRef.current;
    const from = currentRef.current;
    if (!held || !from) {
      return;
    }
    const dx = event.clientX - held.x;
    const dy = event.clientY - held.y;
    if (dx === 0 && dy === 0) {
      return;
    }
    held.x = event.clientX;
    held.y = event.clientY;
    const { vertex } = held;
    if (vertex === null) {
      setView((value) => ({ ...(value ?? from), x: (value ?? from).x + dx, y: (value ?? from).y + dy }));
      return;
    }
    // 動かしている間に、全体の大きさが変わらないようにする
    setView((value) => value ?? from);
    setPoints((list) =>
      list.map((p, i) => (i === vertex ? { x: p.x + dx / from.scale, y: p.y + dy / from.scale } : p)),
    );
  }
  const endDrag = () => {
    dragRef.current = null;
  };
  const zoomCenter = (factor: number) => size && zoom(factor, size.width / 2, size.height / 2);

  return (
    <>
      <div className="graph-bar">
        <span
          className="test-note"
          title="頂点をドラッグすると動かせます。スクロール（「移り変わり」ではピンチか ⌘ ＋スクロール）で拡大・縮小し、何もないところをドラッグすると全体が動きます"
        >
          {`頂点 ${graph.count} 個・辺 ${graph.edges.length} 本・連結成分 ${groups.length} 個${
            graph.directed ? "（向きを見ないで数えたもの）" : ""
          }`}
        </span>
        {points !== initial && (
          <button type="button" className="case-action" onClick={() => setPoints(initial)}>
            動かした頂点を戻す
          </button>
        )}
        <button type="button" className="case-action" aria-label="縮小" onClick={() => zoomCenter(1 / 1.25)}>
          −
        </button>
        <button type="button" className="case-action" aria-label="拡大" onClick={() => zoomCenter(1.25)}>
          ＋
        </button>
        <button type="button" className="case-action" onClick={() => setView(null)}>
          全体を表示
        </button>
      </div>
      <svg
        ref={svgRef}
        className="graph-picture"
        role="img"
        aria-label={`頂点 ${graph.count} 個、辺 ${graph.edges.length} 本のグラフ`}
        onPointerDown={startDrag}
        onPointerMove={drag}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onLostPointerCapture={endDrag}
      >
        <defs>
          <marker id={arrow} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto">
            <path className="graph-arrow" d="M0,0 L10,5 L0,10 z" />
          </marker>
        </defs>
        {current && (
          <g transform={`translate(${current.x} ${current.y}) scale(${current.scale})`}>
            <Drawing
              graph={graph}
              points={points}
              edges={edges}
              groups={groups}
              colored={colored}
              marked={marked}
              arrow={arrow}
            />
          </g>
        )}
      </svg>
    </>
  );
}

export default GraphPicture;
