// グラフの頂点の置き場所を決める（Phase 49。ライブラリは使わない。D-031）。
// 連結成分ごとに、2 頂点の画面の上の距離が、辺をたどった距離に比例するように少しずつ動かし（stress majorization）、
// できた成分を、重ならないように並べる。乱数の種は決まっているので、同じグラフなら毎回同じ絵になる。
// 根付き木として見るときは、根を上に置き、深さごとに段をそろえる（layoutForest）
import type { GraphEdge } from "./graphText";

export type Point = { x: number; y: number };

export const NODE_RADIUS = 15;
// 辺 1 本の長さの目安
const EDGE_LENGTH = 84;
// 頂点の中心どうしの、最低の距離
const MIN_DISTANCE = NODE_RADIUS * 2 + 10;
export const MARGIN = NODE_RADIUS + 16;
// 根付き木の、隣の頂点との間隔と、段の高さの最低
const SIBLING_GAP = NODE_RADIUS * 2 + 16;
const LEVEL_HEIGHT = 72;
// 子が横に離れている段は、離れた分のこの割合まで高くする（線が寝て、隣の頂点の下を通らないように）
const LEVEL_SLOPE = 0.5;

// 連結成分（向きは見ない）。頂点の番号の小さい順
export function components(count: number, edges: GraphEdge[]): number[][] {
  const next = neighbors(count, edges);
  const seen = new Array<boolean>(count).fill(false);
  const result: number[][] = [];
  for (let start = 0; start < count; start++) {
    if (seen[start]) {
      continue;
    }
    seen[start] = true;
    const queue = [start];
    for (let i = 0; i < queue.length; i++) {
      for (const v of next[queue[i]]) {
        if (!seen[v]) {
          seen[v] = true;
          queue.push(v);
        }
      }
    }
    result.push(queue);
  }
  return result;
}

function neighbors(count: number, edges: GraphEdge[]): number[][] {
  const next: number[][] = Array.from({ length: count }, () => []);
  for (const { from, to } of edges) {
    if (from !== to) {
      next[from].push(to);
      next[to].push(from);
    }
  }
  return next;
}

// 成分の中の、全部の組の距離（size × size）。番号は成分の中の順
function distances(members: number[], next: number[][]): Float64Array {
  const size = members.length;
  const index = new Map(members.map((v, i) => [v, i]));
  const local = members.map((v) => next[v].map((u) => index.get(u) ?? 0));
  const result = new Float64Array(size * size).fill(-1);
  for (let s = 0; s < size; s++) {
    result[s * size + s] = 0;
    const queue = [s];
    for (let i = 0; i < queue.length; i++) {
      const u = queue[i];
      for (const v of local[u]) {
        if (result[s * size + v] < 0) {
          result[s * size + v] = result[s * size + u] + 1;
          queue.push(v);
        }
      }
    }
  }
  return result;
}

// 決まった種の乱数（0 以上 1 未満）
function makeRandom(seed: number): () => number {
  let state = seed;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

// 動かす前の置き方の候補。遠い頂点からの距離を座標にするもの、円に並べるもの、乱数のもの
function starts(size: number, dist: Float64Array): Point[][] {
  const random = makeRandom(1);
  const farthest = (score: (v: number) => number) => {
    let best = 0;
    for (let v = 1; v < size; v++) {
      if (score(v) > score(best)) {
        best = v;
      }
    }
    return best;
  };
  const a = farthest((v) => dist[v]);
  const b = farthest((v) => dist[a * size + v]);
  const c = farthest((v) => Math.min(dist[a * size + v], dist[b * size + v]));
  const jitter = () => (random() - 0.5) * 0.4;
  const pivots = Array.from({ length: size }, (_, v) => ({
    x: dist[a * size + v] - dist[b * size + v] + jitter(),
    y: 2 * dist[c * size + v] + jitter(),
  }));
  const circle = Array.from({ length: size }, (_, v) => ({
    x: Math.cos((2 * Math.PI * v) / size) * Math.sqrt(size),
    y: Math.sin((2 * Math.PI * v) / size) * Math.sqrt(size),
  }));
  const scattered = () =>
    Array.from({ length: size }, () => ({ x: random() * Math.sqrt(size) * 2, y: random() * Math.sqrt(size) * 2 }));
  const count = size <= 40 ? 6 : size <= 120 ? 2 : 0;
  return [pivots, ...(size <= 250 ? [circle] : []), ...Array.from({ length: count }, scattered)];
}

// 1 つの成分を置く。候補のそれぞれから動かし、距離のずれ（stress）がいちばん小さいものを使う
function placeComponent(members: number[], next: number[][]): Point[] {
  const size = members.length;
  if (size === 1) {
    return [{ x: 0, y: 0 }];
  }
  const dist = distances(members, next);
  let best: Point[] = [];
  let bestStress = Infinity;
  for (const points of starts(size, dist)) {
    let stress = Infinity;
    for (let round = 0; round < 200; round++) {
      let total = 0;
      for (let i = 0; i < size; i++) {
        let x = 0;
        let y = 0;
        let weights = 0;
        for (let j = 0; j < size; j++) {
          if (i === j) {
            continue;
          }
          const d = dist[i * size + j];
          const dx = points[i].x - points[j].x;
          const dy = points[i].y - points[j].y;
          const length = Math.sqrt(dx * dx + dy * dy) || 1e-6;
          const weight = 1 / (d * d);
          x += weight * (points[j].x + (d * dx) / length);
          y += weight * (points[j].y + (d * dy) / length);
          weights += weight;
          total += weight * (length - d) * (length - d);
        }
        points[i] = { x: x / weights, y: y / weights };
      }
      const settled = stress - total < total * 1e-4;
      stress = total;
      if (settled) {
        break;
      }
    }
    if (stress < bestStress) {
      bestStress = stress;
      best = points;
    }
  }
  return spread(best.map(({ x, y }) => ({ x: x * EDGE_LENGTH, y: y * EDGE_LENGTH })));
}

// 近すぎる頂点を離す。全体を広げてから、まだ近いものを押し合わせる
function spread(points: Point[]): Point[] {
  const size = points.length;
  const nearest = points.map((p, i) =>
    Math.min(...points.map((q, j) => (i === j ? Infinity : Math.hypot(p.x - q.x, p.y - q.y)))),
  );
  // いちばん近い組に合わせると、ほかが広がりすぎることがあるので、近いほうから 1 割の頂点に合わせる
  const typical = [...nearest].sort((a, b) => a - b)[Math.floor(size / 10)];
  const scale = Math.min(2, Math.max(1, MIN_DISTANCE / Math.max(typical, 1)));
  const result = points.map(({ x, y }) => ({ x: x * scale, y: y * scale }));
  for (let round = 0; round < 50; round++) {
    let moved = false;
    for (let i = 0; i < size; i++) {
      for (let j = i + 1; j < size; j++) {
        const dx = result[j].x - result[i].x;
        const dy = result[j].y - result[i].y;
        const length = Math.hypot(dx, dy);
        if (length >= MIN_DISTANCE - 0.01) {
          continue;
        }
        const push = (MIN_DISTANCE - length) / 2;
        // 同じ場所にあるときは、番号で決めた向きに離す
        const ux = length > 1e-6 ? dx / length : Math.cos(i + j);
        const uy = length > 1e-6 ? dy / length : Math.sin(i + j);
        result[i] = { x: result[i].x - ux * push, y: result[i].y - uy * push };
        result[j] = { x: result[j].x + ux * push, y: result[j].y + uy * push };
        moved = true;
      }
    }
    if (!moved) {
      break;
    }
  }
  return result;
}

// 連結成分が、どれも木か（向きは見ない）。groups は components の結果
export function isForest(count: number, edges: GraphEdge[], groups: number[][]): boolean {
  // つなぐのに要る数ちょうどなら、閉路も多重辺も自己ループもない
  return edges.length === count - groups.length;
}

// 成分ごとの根。chosen があれば、それを含む成分ではそれを使う。有向で、入ってくる辺のない頂点が 1 つだけなら、それ。
// どちらでもなければ、番号のいちばん小さい頂点
export function rootsOf(edges: GraphEdge[], directed: boolean, groups: number[][], chosen: number | null): number[] {
  const hasParent = new Set(edges.map((edge) => edge.to));
  return groups.map((members) => {
    if (chosen !== null && members.includes(chosen)) {
      return chosen;
    }
    const tops = directed ? members.filter((v) => !hasParent.has(v)) : [];
    return tops.length === 1 ? tops[0] : members[0];
  });
}

// 根を上に、子を番号の順に左から並べる。となりの部分木とは、同じ段の頂点どうしが重ならないところまで近づける
function placeTree(members: number[], next: number[][], root: number): Point[] {
  const order = [root];
  const depth = new Map([[root, 0]]);
  const children = new Map<number, number[]>();
  for (let i = 0; i < order.length; i++) {
    const v = order[i];
    const below = next[v].filter((u) => !depth.has(u)).sort((a, b) => a - b);
    children.set(v, below);
    for (const u of below) {
      depth.set(u, (depth.get(v) ?? 0) + 1);
      order.push(u);
    }
  }
  // 部分木の、段ごとの左端と右端（部分木の根を 0 とした位置）
  const outlines = new Map<number, { left: number[]; right: number[] }>();
  // 親から見た、横の位置
  const offset = new Map([[root, 0]]);
  for (const v of [...order].reverse()) {
    const below = children.get(v) ?? [];
    const left: number[] = [];
    const right: number[] = [];
    const shifts = below.map((u) => {
      const outline = outlines.get(u) ?? { left: [0], right: [0] };
      let shift = 0;
      for (let d = 0; d < Math.min(right.length, outline.left.length); d++) {
        shift = Math.max(shift, right[d] + SIBLING_GAP - outline.left[d]);
      }
      outline.left.forEach((value, d) => {
        left[d] ??= value + shift;
        right[d] = outline.right[d] + shift;
      });
      outlines.delete(u);
      return shift;
    });
    const middle = below.length > 0 ? shifts[shifts.length - 1] / 2 : 0;
    below.forEach((u, i) => offset.set(u, shifts[i] - middle));
    outlines.set(v, { left: [0, ...left.map((x) => x - middle)], right: [0, ...right.map((x) => x - middle)] });
  }
  const x = new Map<number, number>();
  for (const v of order) {
    x.set(v, (x.get(v) ?? 0) + (offset.get(v) ?? 0));
    for (const u of children.get(v) ?? []) {
      x.set(u, x.get(v) ?? 0);
    }
  }
  // 段ごとの高さ。tops[d] は、深さ d の段の位置
  const heights: number[] = [];
  for (const v of order) {
    const d = depth.get(v) ?? 0;
    heights[d] = Math.max(heights[d] ?? LEVEL_HEIGHT, Math.abs(offset.get(v) ?? 0) * LEVEL_SLOPE);
  }
  const tops = [0];
  for (let d = 1; d < heights.length; d++) {
    tops[d] = tops[d - 1] + heights[d];
  }
  return members.map((v) => ({ x: x.get(v) ?? 0, y: tops[depth.get(v) ?? 0] }));
}

export function layoutGraph(count: number, edges: GraphEdge[], groups: number[][]): Point[] {
  const next = neighbors(count, edges);
  return arrange(count, groups, (members) => placeComponent(members, next));
}

// 根付き木として置く（isForest のときだけ）。roots は、groups と同じ順の根
export function layoutForest(count: number, edges: GraphEdge[], groups: number[][], roots: number[]): Point[] {
  const next = neighbors(count, edges);
  return arrange(count, groups, (members, i) => placeTree(members, next, roots[i]));
}

// 成分ごとに置いてから、重ならないように並べる
function arrange(count: number, groups: number[][], place: (members: number[], index: number) => Point[]): Point[] {
  const boxes = groups.map((members, i) => {
    const placed = place(members, i);
    const left = Math.min(...placed.map((p) => p.x));
    const top = Math.min(...placed.map((p) => p.y));
    return {
      members,
      placed: placed.map((p) => ({ x: p.x - left + MARGIN, y: p.y - top + MARGIN })),
      width: Math.max(...placed.map((p) => p.x)) - left + MARGIN * 2,
      height: Math.max(...placed.map((p) => p.y)) - top + MARGIN * 2,
    };
  });
  // 大きい成分から、左から右へ置き、幅を超えたら次の段へ
  boxes.sort((a, b) => b.members.length - a.members.length);
  const area = boxes.reduce((sum, box) => sum + box.width * box.height, 0);
  const limit = Math.max(Math.sqrt(area * 1.6), ...boxes.map((box) => box.width));
  const points = new Array<Point>(count);
  let x = 0;
  let y = 0;
  let rowHeight = 0;
  for (const box of boxes) {
    if (x > 0 && x + box.width > limit) {
      x = 0;
      y += rowHeight;
      rowHeight = 0;
    }
    box.members.forEach((v, i) => {
      points[v] = { x: x + box.placed[i].x, y: y + box.placed[i].y };
    });
    x += box.width;
    rowHeight = Math.max(rowHeight, box.height);
  }
  return points;
}
