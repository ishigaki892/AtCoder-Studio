// 中央の「移り変わり」のタブ（kp。Phase 53 作業 2。D-291）。watch の変数の値を、変わった時点ごとに見る。
// 左に main.kp（記録したときの中身）と今の行、右に変数の値。再生・前後・スライダーで動かす
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { EditorView } from "@codemirror/view";
import type { Traced } from "../ipc/run";
import { createCodeState } from "../editor/Editor";
import Splitter from "../layout/Splitter";
import { clamp } from "../layout/sizes";
import { stoppedLineEffect } from "../editor/breakpoints";
import GraphPicture from "./GraphPicture";
import { components, isForest, layoutForest, layoutGraph, rootsOf } from "./graphLayout";
import { MAX_EDGES, MAX_VERTICES } from "./graphText";
import {
  changedItems,
  parseTrace,
  same,
  toGraph,
  valueAt,
  valueText,
  type TraceValue,
  type TraceVar,
} from "./traceData";

// 等速で、次の変化まで待つ時間（ミリ秒）
const INTERVAL_MS = 600;
// コードと値の欄の、最低の幅（画素）
const MIN_WIDTH = 140;
const SPEEDS = [0.5, 1, 2, 5, 20];
// 二分木で描くヒープの大きさの上限（6 段）。超えたら横 1 列で出す
const MAX_HEAP = 63;

type ValueProps = { value: TraceValue; previous: TraceValue | undefined };

const cellClass = (changed: boolean) => (changed ? "trace-cell changed" : "trace-cell");

function ListValue({ value, previous }: { value: TraceValue[]; previous: TraceValue | undefined }) {
  const changed = changedItems(previous, value);
  return (
    <div className="trace-list">
      {value.map((item, i) => (
        <span key={i} className="trace-item">
          <span className="trace-index">{i}</span>
          <span className={cellClass(changed.has(i))}>{valueText(item)}</span>
        </span>
      ))}
    </div>
  );
}

// 行の中身。文字列の行は 1 文字ずつに分ける
function cellsOf(row: TraceValue | undefined): TraceValue[] {
  return typeof row === "string" ? Array.from(row) : Array.isArray(row) ? row : row === undefined ? [] : [row];
}

function GridValue({ value, previous }: { value: TraceValue[]; previous: TraceValue | undefined }) {
  const rows = value.map(cellsOf);
  const before = Array.isArray(previous) ? previous.map(cellsOf) : null;
  const width = rows.reduce((most, row) => Math.max(most, row.length), 0);
  return (
    <table className="trace-grid">
      <thead>
        <tr>
          <th />
          {Array.from({ length: width }, (_, j) => (
            <th key={j}>{j}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row, i) => (
          <tr key={i}>
            <th>{i}</th>
            {row.map((cell, j) => (
              <td key={j} className={cellClass(before !== null && !same(before[i]?.[j], cell))}>
                {valueText(cell)}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

// [キー, 値] の並び。上の段がキー、下の段が値
function MapValue({ value, previous }: { value: TraceValue[]; previous: TraceValue | undefined }) {
  const pairs = value.map((item) => (Array.isArray(item) ? item : [item, null]));
  const before = Array.isArray(previous)
    ? new Map(previous.map((item) => (Array.isArray(item) ? [JSON.stringify(item[0]), item[1]] : ["", null])))
    : null;
  return (
    <div className="trace-list">
      {pairs.map(([key, item]) => (
        <span key={JSON.stringify(key)} className="trace-item">
          <span className="trace-key">{valueText(key)}</span>
          <span className={cellClass(before !== null && !same(before.get(JSON.stringify(key)), item))}>
            {valueText(item)}
          </span>
        </span>
      ))}
    </div>
  );
}

// 位置 i の子が 2i + 1・2i + 2 の二分木
function HeapValue({ value, previous }: { value: TraceValue[]; previous: TraceValue | undefined }) {
  const changed = changedItems(previous, value);
  const texts = value.map(valueText);
  const levels = Math.floor(Math.log2(value.length)) + 1;
  const cell = Math.max(34, texts.reduce((most, text) => Math.max(most, text.length), 0) * 8 + 12);
  const width = 2 ** (levels - 1) * (cell + 6);
  const at = (i: number) => {
    const depth = Math.floor(Math.log2(i + 1));
    const count = 2 ** depth;
    return { x: ((i + 1 - count + 0.5) * width) / count, y: 16 + depth * 46 };
  };
  return (
    <svg className="trace-heap" width={width} height={levels * 46 - 14} role="img" aria-label="ヒープの二分木">
      {texts.slice(1).map((_, k) => {
        const from = at(k >> 1);
        const to = at(k + 1);
        return <line key={k} className="graph-edge" x1={from.x} y1={from.y} x2={to.x} y2={to.y} />;
      })}
      {texts.map((text, i) => {
        const { x, y } = at(i);
        return (
          <g key={i} className={changed.has(i) ? "trace-marked" : undefined}>
            <rect className="graph-node" x={x - cell / 2} y={y - 12} width={cell} height={24} rx={5} />
            <text className="graph-node-label" x={x} y={y} dominantBaseline="central" textAnchor="middle">
              {text}
            </text>
          </g>
        );
      })}
    </svg>
  );
}

function GraphValue({ value, previous, rooted }: ValueProps & { rooted: boolean }) {
  const drawn = useMemo(() => {
    const graph = toGraph(value);
    if (typeof graph === "string") {
      return graph;
    }
    const { count, edges, directed } = graph;
    if (count > MAX_VERTICES || edges.length > MAX_EDGES) {
      return `大きいので描けません（頂点 ${count} 個・辺 ${edges.length} 本。頂点 ${MAX_VERTICES} 個・辺 ${MAX_EDGES} 本まで）`;
    }
    const groups = components(count, edges);
    const tree = rooted && isForest(count, edges, groups);
    const roots = rootsOf(edges, directed, groups, null);
    return {
      // 根付き木は、上下で親子が分かるので、矢印を付けない
      graph: { count, edges, base: 0 as const, directed: directed && !tree },
      groups,
      key: [tree, count, ...edges.map(({ from, to, label }) => `${from} ${to} ${label ?? ""}`)].join(","),
      place: () => (tree ? layoutForest(count, edges, groups, roots) : layoutGraph(count, edges, groups)),
    };
  }, [value, rooted]);
  const marked = useMemo(
    () => (Array.isArray(value) ? changedItems(previous, value) : new Set<number>()),
    [value, previous],
  );
  if (typeof drawn === "string") {
    return <div className="graph-error">{drawn}</div>;
  }
  return (
    <div className="trace-graph">
      <GraphPicture
        key={drawn.key}
        graph={drawn.graph}
        groups={drawn.groups}
        place={drawn.place}
        colored={false}
        marked={marked}
        pinchOnly
      />
    </div>
  );
}

function ValueView({ view, value, previous }: ValueProps & { view: string }) {
  if (!Array.isArray(value)) {
    return <span className={cellClass(previous !== undefined)}>{value === null ? "（まだ作っていません）" : valueText(value)}</span>;
  }
  if (value.length === 0) {
    return <span className="case-none">（空）</span>;
  }
  if (view === "graph" || view === "tree") {
    return <GraphValue value={value} previous={previous} rooted={view === "tree"} />;
  }
  if (view === "grid") {
    return <GridValue value={value} previous={previous} />;
  }
  if (view === "map") {
    return <MapValue value={value} previous={previous} />;
  }
  if (view === "heap" && value.length <= MAX_HEAP) {
    return <HeapValue value={value} previous={previous} />;
  }
  if (view === "value") {
    // タプル
    return <span className={cellClass(previous !== undefined)}>{valueText(value)}</span>;
  }
  return <ListValue value={value} previous={previous} />;
}

// 1 つの変数。値が変わらない間は描き直さない
const VariableCard = memo(function VariableCard({
  variable,
  value,
  previous,
  cut,
  fresh,
}: ValueProps & { variable: TraceVar; cut: boolean; fresh: boolean }) {
  return (
    <section className={fresh ? "trace-card fresh" : "trace-card"} data-trace-var={variable.id}>
      <div className="trace-card-head">
        <span className="trace-name">{variable.name}</span>
        <span className="trace-type">{variable.type}</span>
        {Array.isArray(value) && variable.view !== "value" && <span className="trace-type">{value.length} 個</span>}
        {cut && <span className="trace-type">大きいので、一部だけを記録しています</span>}
      </div>
      <div className="trace-card-body">
        <ValueView view={variable.view} value={value} previous={previous} />
      </div>
    </section>
  );
});

// 記録したときの main.kp。今の行を強調し、見えるところまで動かす
function TraceCode({ source, line, hidden }: { source: string; line: number | null; hidden: boolean }) {
  const hostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  useEffect(() => {
    if (!hostRef.current) {
      return;
    }
    const view = new EditorView({ parent: hostRef.current, state: createCodeState(source) });
    viewRef.current = view;
    return () => {
      viewRef.current = null;
      view.destroy();
    };
  }, [source]);
  useEffect(() => {
    const view = viewRef.current;
    if (!view || hidden) {
      return;
    }
    const effect = stoppedLineEffect(view.state, line);
    if (effect) {
      view.dispatch({ effects: effect });
    }
    if (line !== null && line >= 1 && line <= view.state.doc.lines) {
      view.dispatch({ effects: EditorView.scrollIntoView(view.state.doc.line(line).from, { y: "nearest", yMargin: 60 }) });
    }
  }, [source, line, hidden]);
  return <div className="trace-code" ref={hostRef} />;
}

const EXAMPLE = "watch dist, q\nwatch g as graph";

function Guide({ reached }: { reached: boolean }) {
  return (
    <div className="trace-guide">
      <p>
        {reached
          ? "記録された変数がありません。watch の行を一度も通らなかったようです。"
          : "main.kp に watch がありません。見たい変数を watch で書くと、値の移り変わりを見られます。"}
      </p>
      <pre className="case-text">{EXAMPLE}</pre>
      <p className="test-note">
        変数を作ったあとの行に書きます。as で見せ方を選べます（graph・tree・heap・grid・list）。提出する C++ からは消えます。
      </p>
    </div>
  );
}

function TraceView({
  source,
  traced,
  hidden,
  onLeave,
  onClose,
  ratio,
  onRatio,
}: {
  // 記録したときの main.kp
  source: string;
  // main.kp に watch がなければ null（記録せずに、書き方を案内する）
  traced: Traced | null;
  hidden: boolean;
  // タブが隠れたとき、見ていた行を知らせる（エディタで強調する）
  onLeave: (line: number | null) => void;
  onClose: () => void;
  // 左のコードの幅の割合。境目のドラッグで変える
  ratio: number;
  onRatio: (ratio: number) => void;
}) {
  const trace = useMemo(() => (traced ? parseTrace(traced.text) : null), [traced]);
  const last = (trace?.frames.length ?? 0) - 1;
  const [frame, setFrame] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState(1);
  const valuesRef = useRef<HTMLDivElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const current = trace?.frames[frame] ?? null;
  const line = current?.line ?? null;

  const onLeaveRef = useRef(onLeave);
  onLeaveRef.current = onLeave;
  useEffect(() => {
    if (hidden) {
      setPlaying(false);
      onLeaveRef.current(line);
    }
  }, [hidden]);

  useEffect(() => {
    if (!playing) {
      return;
    }
    if (frame >= last) {
      setPlaying(false);
      return;
    }
    const timer = setTimeout(() => setFrame(frame + 1), INTERVAL_MS / speed);
    return () => clearTimeout(timer);
  }, [playing, frame, last, speed]);

  function go(next: number) {
    setPlaying(false);
    setFrame(Math.min(Math.max(next, 0), last));
  }

  function dragSplit(clientX: number) {
    const box = bodyRef.current?.getBoundingClientRect();
    // 両方の最低の幅が入らないほど狭いときは、動かさない
    if (box && box.width > MIN_WIDTH * 2) {
      onRatio(clamp(clientX - box.left, MIN_WIDTH, box.width - MIN_WIDTH) / box.width);
    }
  }

  if (!traced || !trace || last < 0) {
    return (
      <div className="trace-view" hidden={hidden}>
        <div className="trace-bar">
          <button type="button" className="case-action" onClick={onClose}>
            閉じる
          </button>
        </div>
        <Guide reached={traced !== null} />
      </div>
    );
  }
  const notes = [
    trace.end === "limit" ? "記録の上限（1 万回か 16 MiB）に達したので、そこまでの記録です" : null,
    traced.problem !== null ? `プログラムが途中で終わったので、そこまでの記録です（${traced.problem}）` : null,
  ].filter((note) => note !== null);
  return (
    <div className="trace-view" hidden={hidden}>
      <div className="trace-bar">
        <button type="button" className="case-action" disabled={frame === 0} onClick={() => go(0)}>
          最初へ
        </button>
        <button type="button" className="case-action" disabled={frame === 0} onClick={() => go(frame - 1)}>
          戻る
        </button>
        <button
          type="button"
          className="case-action trace-play"
          onClick={() => {
            // 最後まで見たあとは、最初から再生する
            if (!playing && frame >= last) {
              setFrame(0);
            }
            setPlaying(!playing);
          }}
        >
          {playing ? "一時停止" : "再生"}
        </button>
        <button type="button" className="case-action" disabled={frame >= last} onClick={() => go(frame + 1)}>
          進む
        </button>
        <button type="button" className="case-action" disabled={frame >= last} onClick={() => go(last)}>
          最後へ
        </button>
        <input
          className="trace-slider"
          type="range"
          min={0}
          max={last}
          value={frame}
          aria-label="変化の位置（←・→ で 1 つずつ動きます）"
          title="←・→ で 1 つずつ動きます"
          onChange={(event) => go(event.target.valueAsNumber)}
        />
        <label className="trace-speed">
          速さ
          <select className="settings-select" value={speed} onChange={(event) => setSpeed(Number(event.target.value))}>
            {SPEEDS.map((value) => (
              <option key={value} value={value}>
                {value} 倍
              </option>
            ))}
          </select>
        </label>
        <button type="button" className="case-action" title="このタブを閉じて、エディタに戻ります" onClick={onClose}>
          閉じる
        </button>
      </div>
      <div className="test-note">
        {`${frame + 1} / ${last + 1} 番目の変化・${line} 行目（${current?.step} 番目の文）・入力：${traced.input}・変わった変数：`}
        {/* 欄の外にあっても、どれが変わったかが分かるように */}
        {trace.vars
          .filter((variable) => valueAt(trace.history.get(variable.id) ?? [], frame)?.fresh)
          .map((variable) => (
            <button
              key={variable.id}
              type="button"
              className="trace-jump"
              title="この変数が見えるところまで動かします"
              onClick={() =>
                valuesRef.current?.querySelector(`[data-trace-var="${variable.id}"]`)?.scrollIntoView({ block: "nearest" })
              }
            >
              {variable.name}
            </button>
          ))}
      </div>
      {notes.map((note) => (
        <div key={note} className="graph-error">
          {note}
        </div>
      ))}
      <div className="trace-body" ref={bodyRef}>
        <div className="trace-side" style={{ flexGrow: ratio }}>
          <TraceCode source={source} line={line} hidden={hidden} />
        </div>
        <Splitter orientation="vertical" className="trace-splitter" onDrag={dragSplit} />
        <div className="trace-values" ref={valuesRef} style={{ flexGrow: 1 - ratio }}>
          {trace.vars.map((variable) => {
            const found = valueAt(trace.history.get(variable.id) ?? [], frame);
            return (
              found && (
                <VariableCard
                  key={variable.id}
                  variable={variable}
                  value={found.current.value}
                  previous={found.previous}
                  cut={found.current.cut}
                  fresh={found.fresh}
                />
              )
            );
          })}
        </div>
      </div>
    </div>
  );
}

export default TraceView;
