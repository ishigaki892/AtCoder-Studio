// watch の変数の移り変わりの記録を読む（kp。Phase 53 作業 2。D-291）。形は kpc の docs/design/visual.md 3.3
import type { GraphEdge } from "./graphText";

export type TraceValue = number | string | boolean | null | TraceValue[] | { [key: string]: TraceValue };

export type TraceVar = { id: number; name: string; type: string; view: string; line: number };

// ある時点（frame）で変わった値。cut は、大きくて一部を省いた
export type Change = { frame: number; value: TraceValue; cut: boolean };

export type Trace = {
  vars: TraceVar[];
  // 変化のあった時点。step は何番目の文か、line は変えた文の行
  frames: { step: number; line: number }[];
  // 変数ごとの変化（古い順）
  history: Map<number, Change[]>;
  // finished・stopped（途中で終わった）・limit（記録の上限）。強制終了されて最後の行がなければ null
  end: string | null;
};

export function parseTrace(text: string): Trace {
  const trace: Trace = { vars: [], frames: [], history: new Map(), end: null };
  for (const line of text.split("\n")) {
    if (line === "") {
      continue;
    }
    let item;
    try {
      item = JSON.parse(line);
    } catch {
      // 強制終了されて、途中で切れた最後の行
      break;
    }
    if (typeof item.end === "string") {
      trace.end = item.end;
    } else if (typeof item.name === "string") {
      trace.vars.push({ id: item.var, name: item.name, type: item.type, view: item.view, line: item.line });
      trace.history.set(item.var, []);
    } else if (typeof item.step === "number") {
      const changes = trace.history.get(item.var);
      if (!changes) {
        continue;
      }
      // 1 つの文で変わったものは、同じ時点にまとめる
      const last = trace.frames[trace.frames.length - 1];
      const again = changes[changes.length - 1]?.frame === trace.frames.length - 1;
      if (!last || last.step !== item.step || last.line !== item.line || again) {
        trace.frames.push({ step: item.step, line: item.line });
      }
      changes.push({ frame: trace.frames.length - 1, value: item.value, cut: item.cut === true });
    }
  }
  return trace;
}

// その時点での値と、1 つ前の値。まだ記録がなければ null。fresh は、ちょうどその時点で変わった
export function valueAt(changes: Change[], frame: number) {
  let low = 0;
  let high = changes.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (changes[middle].frame <= frame) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  if (low === 0) {
    return null;
  }
  const current = changes[low - 1];
  const fresh = current.frame === frame;
  return { current, fresh, previous: fresh && low >= 2 ? changes[low - 2].value : undefined };
}

export function same(a: TraceValue | undefined, b: TraceValue | undefined): boolean {
  return a === b || JSON.stringify(a) === JSON.stringify(b);
}

// 列のうち、変わった要素の番号。長さが変わったときは、前後の同じ部分を除いた間（先頭を取り出した deque の全部に色が付かないように）
export function changedItems(previous: TraceValue | undefined, current: TraceValue[]): Set<number> {
  const result = new Set<number>();
  if (!Array.isArray(previous)) {
    return result;
  }
  if (previous.length === current.length) {
    current.forEach((item, i) => {
      if (!same(item, previous[i])) {
        result.add(i);
      }
    });
    return result;
  }
  const shorter = Math.min(previous.length, current.length);
  let head = 0;
  while (head < shorter && same(previous[head], current[head])) {
    head++;
  }
  let tail = 0;
  while (tail < shorter - head && same(previous[previous.length - 1 - tail], current[current.length - 1 - tail])) {
    tail++;
  }
  for (let i = head; i < current.length - tail; i++) {
    result.add(i);
  }
  return result;
}

export function valueText(value: TraceValue): string {
  if (typeof value === "string") {
    // 空・空白を含む文字列は、見えるように引用符を付ける
    return value === "" || /\s/.test(value) ? JSON.stringify(value) : value;
  }
  if (Array.isArray(value)) {
    return `[${value.map(valueText).join(", ")}]`;
  }
  if (value !== null && typeof value === "object") {
    return `{ ${Object.entries(value)
      .map(([key, item]) => `${key}: ${valueText(item)}`)
      .join(", ")} }`;
  }
  return String(value);
}

export type TraceGraph = { count: number; directed: boolean; edges: GraphEdge[] };

// 隣接リスト（[[int]]・[[(int, …)]]）か、親の番号の列（[int]・dsu の代表）を、グラフとして読む。読めなければ理由。
// 隣接リストは、どの辺にも逆向きの辺があれば無向とする。親の列は、範囲の外の番号（-1 など）と自分自身を、親なしとする
export function toGraph(value: TraceValue): TraceGraph | string {
  if (!Array.isArray(value)) {
    return "グラフとして読めない値です";
  }
  const count = value.length;
  const inside = (v: TraceValue): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0 && v < count;
  if (count > 0 && !value.some(Array.isArray)) {
    const edges = value.flatMap((parent, child) =>
      inside(parent) && parent !== child ? [{ from: parent, to: child, label: null }] : [],
    );
    return { count, directed: true, edges };
  }
  const edges: GraphEdge[] = [];
  for (const [from, row] of value.entries()) {
    if (!Array.isArray(row)) {
      return "隣接リストとして読めない値です";
    }
    for (const item of row) {
      const to = Array.isArray(item) ? item[0] : item;
      if (!inside(to)) {
        return `${from} 番の行に、頂点の番号でない値があります（${valueText(item)}）`;
      }
      const rest = Array.isArray(item) ? item.slice(1) : [];
      edges.push({ from, to, label: rest.length > 0 ? rest.map(valueText).join(",") : null });
    }
  }
  const counts = new Map<string, number>();
  const key = (from: number, to: number, label: string | null) => `${from} ${to} ${label ?? ""}`;
  for (const { from, to, label } of edges) {
    counts.set(key(from, to, label), (counts.get(key(from, to, label)) ?? 0) + 1);
  }
  const undirected = edges.every(
    ({ from, to, label }) => counts.get(key(from, to, label)) === counts.get(key(to, from, label)),
  );
  return { count, directed: !undirected, edges: undirected ? edges.filter(({ from, to }) => from <= to) : edges };
}
