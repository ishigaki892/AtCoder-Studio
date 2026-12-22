// 中央の「グラフ」のタブ（Phase 49）。「テスト結果」の「グラフで見る」か、貼り付けた入力を、グラフとして描く。
// 入力の形・向き・重み・番号の始まりは推測した値を初めに入れ、違っていれば利用者が直す（graphText.ts）
import { useEffect, useMemo, useRef, useState } from "react";
import { MAX_EDGES, MAX_VERTICES, readGraph, resolveOptions } from "./graphText";
import type { Graph, GraphFormat, GraphOptions } from "./graphText";
import { components, isForest, layoutForest, layoutGraph, rootsOf } from "./graphLayout";
import GraphPicture from "./GraphPicture";

// 開くもとの入力
export type GraphRequest = {
  text: string;
  // ケースの名前（sample-1 など）。貼り付けるために開いたときは null
  name: string | null;
  // どのテストケースのフォルダのものか。同じ問題の別のケースを開いたときは、直した読み方を引き継ぐ
  source: string | null;
  // 入力が大きくて先頭しか届いていないので、text を空にした（E-14）
  truncated: boolean;
};

const FORMATS: { value: GraphFormat; label: string; hint: string }[] = [
  { value: "edges", label: "辺の一覧", hint: "初めの 2 つの数が N と M で、辺が M 行" },
  { value: "tree", label: "木", hint: "初めの数が N で、辺が N-1 行" },
  { value: "parents", label: "番号の列", hint: "1 行に並んだ、親 P_2…P_N（N-1 個）か、行き先 A_1…A_N（N 個）" },
  { value: "matrix", label: "隣接行列", hint: "N 行 N 列。0・-1・「-」「.」「x」は、辺なし" },
];

// 見せ方。根付き木にするか（rooted。null なら、番号の列のときだけ）・根の番号（画面の番号。null なら推測）・色分け
type Display = { rooted: boolean | null; root: number | null; colored: boolean };

// 絵と、頂点の置き方を決めるもの。置き方が変わったら、key を変えて、動かした頂点と拡大を初めに戻す
function pictureOf(graph: Graph, format: GraphFormat, display: Display) {
  const { count, edges, base, directed } = graph;
  const groups = components(count, edges);
  const forest = isForest(count, edges, groups);
  const rooted = forest && (display.rooted ?? format === "parents");
  const chosen = display.root !== null && display.root >= base && display.root < base + count ? display.root - base : null;
  const roots = rootsOf(edges, directed, groups, chosen);
  const key = [count, rooted ? roots.join(" ") : "", ...edges.map(({ from, to }) => `${from} ${to}`)].join(",");
  return {
    groups,
    forest,
    rooted,
    key,
    // 入力欄に出す根。選んでいなければ、番号のいちばん小さい頂点を含む成分の根
    root: (chosen ?? roots[0]) + base,
    place: () => (rooted ? layoutForest(count, edges, groups, roots) : layoutGraph(count, edges, groups)),
  };
}

function GraphView({ request, hidden }: { request: GraphRequest; hidden: boolean }) {
  const [text, setText] = useState(request.text);
  // 利用者が直した読み方。直していないものは、入力から推測する
  const [overrides, setOverrides] = useState<Partial<GraphOptions>>({});
  const [display, setDisplay] = useState<Display>({ rooted: null, root: null, colored: false });
  const sourceRef = useRef(request.source);
  useEffect(() => {
    setText(request.text);
    if (request.source !== sourceRef.current) {
      sourceRef.current = request.source;
      setOverrides({});
      setDisplay((current) => ({ ...current, rooted: null, root: null }));
    }
  }, [request]);

  const options = useMemo(() => resolveOptions(text, overrides), [text, overrides]);
  const result = useMemo(() => readGraph(text, options), [text, options]);
  const picture = useMemo(
    () => (result.ok ? pictureOf(result.graph, options.format, display) : null),
    [result, options.format, display],
  );
  const show = (next: Partial<Display>) => setDisplay((current) => ({ ...current, ...next }));
  const change = (next: Partial<GraphOptions>) => setOverrides((current) => ({ ...current, ...next }));
  const empty = text.trim() === "";
  return (
    <div className="graph-view" hidden={hidden}>
      <div className="graph-options">
        <label>
          入力の形
          <select
            className="settings-select"
            value={options.format}
            title={FORMATS.find((format) => format.value === options.format)?.hint}
            // 形を変えたら、ほかの読み方は、その形で推測し直す
            onChange={(event) => setOverrides({ format: event.target.value as GraphFormat })}
          >
            {FORMATS.map((format) => (
              <option key={format.value} value={format.value}>
                {format.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          番号
          <select
            className="settings-select"
            value={options.base}
            onChange={(event) => change({ base: event.target.value === "0" ? 0 : 1 })}
          >
            <option value={1}>1 から</option>
            <option value={0}>0 から</option>
          </select>
        </label>
        <label title="辺（番号の列・行列）が始まる行。頂点の値などの行があれば、その分だけ後ろにします">
          始まる行
          <input
            className="graph-line"
            type="number"
            min={1}
            value={options.startLine}
            onChange={(event) => {
              const line = event.target.valueAsNumber;
              if (Number.isInteger(line) && line >= 1) {
                change({ startLine: line });
              }
            }}
          />
        </label>
        <label>
          <input
            type="checkbox"
            checked={options.directed}
            onChange={(event) => change({ directed: event.target.checked })}
          />
          有向
        </label>
        {options.format !== "parents" && (
          <label title="辺の行の 3 つ目から後ろ（行列では値）を、辺に添えます">
            <input
              type="checkbox"
              checked={options.weighted}
              onChange={(event) => change({ weighted: event.target.checked })}
            />
            重み
          </label>
        )}
        {Object.keys(overrides).length > 0 && (
          <button
            type="button"
            className="case-action"
            title="直した読み方を捨てて、入力から推測し直します"
            onClick={() => setOverrides({})}
          >
            推測に戻す
          </button>
        )}
      </div>
      {!empty && picture && (
        <div className="graph-options">
          <label
            title={
              picture.forest
                ? "根を上に置き、深さごとに段をそろえます"
                : "閉路・多重辺・自己ループがあるので、根付き木にできません"
            }
          >
            <input
              type="checkbox"
              checked={picture.rooted}
              disabled={!picture.forest}
              onChange={(event) => show({ rooted: event.target.checked })}
            />
            根付き木
          </label>
          {picture.rooted && (
            <label title="この頂点を含む木の根にします。ほかの木の根は、親のない頂点か、番号のいちばん小さい頂点です">
              根
              <input
                className="graph-line"
                type="number"
                min={options.base}
                value={picture.root}
                onChange={(event) => {
                  if (Number.isInteger(event.target.valueAsNumber)) {
                    show({ root: event.target.valueAsNumber });
                  }
                }}
              />
            </label>
          )}
          <label title="大きい順に 8 個の連結成分を色で分けます。残りは灰色です">
            <input
              type="checkbox"
              checked={display.colored}
              onChange={(event) => show({ colored: event.target.checked })}
            />
            連結成分で色分け
          </label>
        </div>
      )}
      <div className="graph-body">
        <label className="graph-input">
          {request.name === null ? "入力" : `入力（${request.name} から）`}
          <textarea
            className="add-case-text"
            value={text}
            spellCheck={false}
            placeholder={"4 3\n1 2\n2 3\n3 4"}
            onChange={(event) => setText(event.target.value)}
          />
          <span className="test-note">
            読み方は推測です。違えば上で直してください。テストケースが複数ある入力は、1 つ分だけを残してください
          </span>
        </label>
        <div className="graph-main">
          {empty ? (
            <div className="panel-empty">
              {request.truncated && `${request.name} の入力は 256 KiB を超えるので、描けません。`}
              {`入力を貼り付けると、グラフを描きます（頂点 ${MAX_VERTICES} 個・辺 ${MAX_EDGES} 本まで）`}
            </div>
          ) : result.ok && picture ? (
            <GraphPicture
              key={picture.key}
              graph={result.graph}
              groups={picture.groups}
              place={picture.place}
              colored={display.colored}
            />
          ) : (
            <div className="graph-error" role="status">
              {!result.ok && result.error}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

export default GraphView;
