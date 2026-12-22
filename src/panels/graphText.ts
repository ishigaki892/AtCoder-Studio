// 貼り付けた入力を、グラフとして読む（Phase 49。docs/phase49/01-research.md §3）。
// 入力だけから「グラフの問題か」は決めない（区間やクエリの一覧も同じ形をしている）。開いたのは利用者なので、
// グラフだとみなして読み方を推測し、違っていれば利用者が直す

// edges：「N M」と M 本の辺。tree：「N」と N-1 本の辺。parents：1 行に並んだ番号（親 P_2…P_N、または行き先 A_1…A_N）。
// matrix：N 行 N 列の隣接行列（空白区切りか、N 文字の行）
export type GraphFormat = "edges" | "tree" | "parents" | "matrix";

export type GraphOptions = {
  format: GraphFormat;
  directed: boolean;
  weighted: boolean;
  // 頂点の番号の始まり
  base: 0 | 1;
  // 辺（番号の列・行列）の始まる行。1 行目が 1
  startLine: number;
};

// 頂点は、0 からの番号で持つ（画面に出す番号は base を足す）
export type GraphEdge = { from: number; to: number; label: string | null };
export type Graph = { count: number; base: 0 | 1; directed: boolean; edges: GraphEdge[] };
export type ReadResult = { ok: true; graph: Graph } | { ok: false; error: string };

// これより大きいものは描かない（重なって読めず、配置の計算も長くなる）
export const MAX_VERTICES = 500;
export const MAX_EDGES = 2000;

type Rows = string[][];

// 先頭の空行の数。頭の行（N）は、その次の行から読む。画面に出す行の番号には、これを足す（E-15）
function leadingBlankLines(text: string): number {
  const first = text.split("\n").findIndex((line) => line.trim() !== "");
  return Math.max(first, 0);
}

// 先頭の空行を除き、行ごとに、空白で区切った語に分ける（間の空の行は、行の番号を保つために空の配列で残す）
function toRows(text: string): Rows {
  return text
    .trimEnd()
    .split("\n")
    .slice(leadingBlankLines(text))
    .map((line) => line.split(/\s+/).filter((word) => word !== ""));
}

function toInt(word: string | undefined): number | null {
  return word !== undefined && /^-?\d{1,15}$/.test(word) ? Number(word) : null;
}

// 初めの 2 つの数（N・M）と、その次の行（1 行目が 1）。「N M」が 1 行でも、N と M が 2 行に分かれていてもよい
function header(rows: Rows) {
  const n = toInt(rows[0]?.[0]);
  const inFirst = (rows[0]?.length ?? 0) >= 2;
  const second = inFirst ? rows[0][1] : rows[1]?.length === 1 ? rows[1][0] : undefined;
  return { n, m: toInt(second), edgesFrom: inFirst ? 2 : 3 };
}

// start 行目から count 行が、どれも同じ語の数（2 つ以上）で、初めの 2 つが頂点の番号になりうるか
function edgeRowsFit(rows: Rows, start: number, count: number, n: number): boolean {
  if (count < 1 || start - 1 + count > rows.length) {
    return false;
  }
  const width = rows[start - 1].length;
  let zero = false;
  let last = false;
  for (let i = start - 1; i < start - 1 + count; i++) {
    const row = rows[i];
    const u = toInt(row[0]);
    const v = toInt(row[1]);
    if (row.length !== width || u === null || v === null || Math.min(u, v) < 0 || Math.max(u, v) > n) {
      return false;
    }
    zero ||= u === 0 || v === 0;
    last ||= u === n || v === n;
  }
  // 0 と N の両方があれば、0 始まりでも 1 始まりでもない
  return !(zero && last);
}

function findEdgeRows(rows: Rows, from: number, count: number, n: number): number | null {
  for (let start = from; start - 1 + count <= rows.length; start++) {
    if (edgeRowsFit(rows, start, count, n)) {
      return start;
    }
  }
  return null;
}

// start 行目からの N-1 本の辺が、木になっているか（閉路がなければ、つながっている）
function isTree(rows: Rows, start: number, n: number): boolean {
  const parent = Array.from({ length: n + 1 }, (_, i) => i);
  const find = (x: number): number => {
    while (parent[x] !== x) {
      x = parent[x];
    }
    return x;
  };
  for (let i = start - 1; i < start - 1 + n - 1; i++) {
    const a = find(Number(rows[i][0]));
    const b = find(Number(rows[i][1]));
    if (a === b) {
      return false;
    }
    parent[a] = b;
  }
  return true;
}

function findTree(rows: Rows, from: number, n: number): number | null {
  const start = findEdgeRows(rows, from, n - 1, n);
  return start !== null && isTree(rows, start, n) ? start : null;
}

// 行列の 1 行。空白区切りの N 個か、N 文字の 1 語
function matrixCells(row: string[] | undefined, n: number): string[] | null {
  if (!row) {
    return null;
  }
  if (row.length === n) {
    return row;
  }
  return row.length === 1 && row[0].length === n ? [...row[0]] : null;
}

// 辺がないことを表す値
function isAbsent(cell: string): boolean {
  return ["0", "-1", "-", ".", "x"].includes(cell);
}

function matrixFits(rows: Rows, start: number, n: number): boolean {
  return n >= 2 && Array.from({ length: n }, (_, i) => matrixCells(rows[start - 1 + i], n)).every((row) => row !== null);
}

// start 行目が、頂点の番号（なしを表す -1 も含む）が length 個並んだ行か
function numberRowFits(rows: Rows, start: number, length: number, n: number): boolean {
  const row = rows[start - 1];
  return (
    length >= 1 &&
    row !== undefined &&
    row.length === length &&
    row.every((word) => {
      const value = toInt(word);
      return value !== null && value >= -1 && value <= n;
    })
  );
}

// 入力の形と、始まる行の推測。当てはまるものがなければ、頭の行の形から決めた既定
function guessShape(rows: Rows): { format: GraphFormat; startLine: number } {
  const { n, m, edgesFrom } = header(rows);
  const single = rows[0]?.length === 1;
  const fallback = { format: single ? ("tree" as const) : ("edges" as const), startLine: 2 };
  if (n === null || n < 1 || n > MAX_VERTICES) {
    return fallback;
  }
  const edges = m !== null && m <= MAX_EDGES ? findEdgeRows(rows, edgesFrom, m, n) : null;
  if (single) {
    if (matrixFits(rows, 2, n)) {
      return { format: "matrix", startLine: 2 };
    }
    if (edgeRowsFit(rows, 2, n - 1, n)) {
      return { format: "tree", startLine: 2 };
    }
    // N と M が 2 行に分かれている
    if (edges === edgesFrom) {
      return { format: "edges", startLine: edges };
    }
    if (numberRowFits(rows, 2, n - 1, n)) {
      return { format: "parents", startLine: 2 };
    }
  } else {
    // 木として読めるとき、2 つ目の数は辺の数でないことがある（「N Q」や「N X Y」）。N-1 本より少なければ、辺の続きが
    // 残っているので木。多ければ、残りの行の数が N-1+Q と合うときだけ木（Q 行のクエリ）
    const tree = findTree(rows, 2, n);
    const isCount = m === null || m < n - 1 || rows.length - (tree ?? 0) + 1 === n - 1 + m;
    if (tree !== null && m !== n - 1 && (edges === null || (tree === edges && isCount))) {
      return { format: "tree", startLine: tree };
    }
    if (edges !== null) {
      return { format: "edges", startLine: edges };
    }
    if (matrixFits(rows, 2, n)) {
      return { format: "matrix", startLine: 2 };
    }
    if (numberRowFits(rows, 2, n - 1, n)) {
      return { format: "parents", startLine: 2 };
    }
  }
  // 頂点の値などの行のあとに、木の辺がある
  const tree = findTree(rows, 3, n);
  if (tree !== null) {
    return { format: "tree", startLine: tree };
  }
  if (numberRowFits(rows, 2, n, n)) {
    return { format: "parents", startLine: 2 };
  }
  return fallback;
}

// 形を利用者が決めたときの、始まる行の推測
function guessStart(rows: Rows, format: GraphFormat): number {
  const { n, m, edgesFrom } = header(rows);
  if (n === null || n < 1 || n > MAX_VERTICES) {
    return 2;
  }
  if (format === "edges") {
    return (m !== null && m <= MAX_EDGES ? findEdgeRows(rows, edgesFrom, m, n) : null) ?? edgesFrom;
  }
  if (format === "tree") {
    return findTree(rows, 2, n) ?? findEdgeRows(rows, 2, n - 1, n) ?? 2;
  }
  for (let start = 2; start <= rows.length; start++) {
    const fits =
      format === "matrix"
        ? matrixFits(rows, start, n)
        : numberRowFits(rows, start, n - 1, n) || numberRowFits(rows, start, n, n);
    if (fits) {
      return start;
    }
  }
  return 2;
}

// 読み方を決める。利用者が直したもの（overrides）はそのまま使い、ほかは入力から推測する
export function resolveOptions(text: string, overrides: Partial<GraphOptions>): GraphOptions {
  const rows = toRows(text);
  const lead = leadingBlankLines(text);
  const guessed = guessShape(rows);
  const format = overrides.format ?? guessed.format;
  // rows の中の行の番号（先頭の空行を除いたもの）
  const startLine =
    overrides.startLine !== undefined
      ? Math.max(overrides.startLine - lead, 1)
      : format === guessed.format
        ? guessed.startLine
        : guessStart(rows, format);
  const { n, m } = header(rows);
  let directed = false;
  let weighted = false;
  let base: 0 | 1 = 1;
  if (n !== null && n >= 1 && n <= MAX_VERTICES) {
    if (format === "edges" || format === "tree") {
      const count = format === "tree" ? n - 1 : Math.min(Math.max(m ?? 0, 0), MAX_EDGES);
      const used = rows.slice(startLine - 1, startLine - 1 + count);
      weighted = used.length > 0 && used.every((row) => row.length >= 3);
      base = used.some((row) => row[0] === "0" || row[1] === "0") ? 0 : 1;
      // 逆向きの辺の組があれば、有向とみなす（無向なら、同じ辺を 2 回書くことはまれ）
      const seen = new Set(used.map((row) => `${row[0]} ${row[1]}`));
      directed = used.some((row) => row[0] !== row[1] && seen.has(`${row[1]} ${row[0]}`));
    } else if (format === "parents") {
      const row = rows[startLine - 1] ?? [];
      directed = true;
      // 0 と N の両方があれば、0 は「なし」（根）とみなす
      base = row.includes("0") && !row.includes(String(n)) ? 0 : 1;
    } else {
      const cells = Array.from({ length: n }, (_, i) => matrixCells(rows[startLine - 1 + i], n) ?? []);
      directed = cells.some((row, i) => row.some((cell, j) => cell !== cells[j]?.[i]));
      weighted = cells.some((row) => row.some((cell) => /\d/.test(cell) && cell !== "1" && !isAbsent(cell)));
    }
  }
  return {
    format,
    startLine: startLine + lead,
    directed: overrides.directed ?? directed,
    weighted: overrides.weighted ?? weighted,
    base: overrides.base ?? base,
  };
}

export function readGraph(text: string, options: GraphOptions): ReadResult {
  const rows = toRows(text);
  const fail = (error: string): ReadResult => ({ ok: false, error });
  const { n, m } = header(rows);
  if (n === null || n < 1) {
    return fail("最初の数を、頂点の数 N として読めません");
  }
  if (n > MAX_VERTICES) {
    return fail(`頂点が ${n} 個あります。描けるのは ${MAX_VERTICES} 個までです`);
  }
  const { format, base, directed, weighted } = options;
  const lead = leadingBlankLines(text);
  const startLine = options.startLine - lead;
  const edges: GraphEdge[] = [];
  // 頂点の番号を 0 からの番号に直す。範囲の外なら null
  const vertex = (word: string | undefined): number | null => {
    const value = toInt(word);
    return value !== null && value >= base && value < base + n ? value - base : null;
  };
  const range = `頂点の番号（${base}〜${base + n - 1}）`;

  if (format === "edges" || format === "tree") {
    const count = format === "tree" ? n - 1 : m;
    if (count === null || count < 0) {
      return fail("2 つ目の数を、辺の数 M として読めません");
    }
    if (count > MAX_EDGES) {
      return fail(`辺が ${count} 本あります。描けるのは ${MAX_EDGES} 本までです`);
    }
    for (let i = 0; i < count; i++) {
      const line = startLine + i;
      const row = rows[line - 1];
      if (!row) {
        return fail(`辺は ${count} 本のはずですが、${startLine + lead} 行目から ${i} 本しかありません`);
      }
      const from = vertex(row[0]);
      const to = vertex(row[1]);
      if (from === null || to === null) {
        return fail(`${line + lead} 行目「${shorten(row)}」の初めの 2 つを、${range}として読めません`);
      }
      edges.push({ from, to, label: weighted && row.length > 2 ? row.slice(2).join(" ") : null });
    }
  } else if (format === "parents") {
    const row = rows[startLine - 1] ?? [];
    if (row.length !== n - 1 && row.length !== n) {
      return fail(`${startLine + lead} 行目の数は ${row.length} 個です。${n - 1} 個（親 P_2…P_N）か ${n} 個（A_1…A_N）が要ります`);
    }
    const isNone = (word: string) => word === "-1" || (base === 1 && word === "0");
    // N 個で、どこも指さないもの（根）があれば親の列、なければ行き先の列（i から A_i への辺）
    const offset = n - row.length;
    const parents = offset === 1 || row.some(isNone);
    for (let i = 0; i < row.length; i++) {
      if (isNone(row[i])) {
        continue;
      }
      const other = vertex(row[i]);
      if (other === null) {
        return fail(`${startLine + lead} 行目の ${i + 1} 個目「${row[i]}」を、${range}として読めません`);
      }
      const self = i + offset;
      edges.push(parents ? { from: other, to: self, label: null } : { from: self, to: other, label: null });
    }
  } else {
    const cells: string[][] = [];
    for (let i = 0; i < n; i++) {
      const row = matrixCells(rows[startLine - 1 + i], n);
      if (row === null) {
        return fail(`${startLine + i + lead} 行目を、行列の ${n} 個の値として読めません`);
      }
      cells.push(row);
    }
    for (let i = 0; i < n; i++) {
      for (let j = directed ? 0 : i; j < n; j++) {
        // 無向なら、片方の向きにだけ書いてあるものも辺とみなす
        const cell = directed || !isAbsent(cells[i][j]) ? cells[i][j] : cells[j][i];
        if (!isAbsent(cell)) {
          edges.push({ from: i, to: j, label: weighted ? cell : null });
        }
      }
    }
    if (edges.length > MAX_EDGES) {
      return fail(`辺が ${edges.length} 本あります。描けるのは ${MAX_EDGES} 本までです`);
    }
  }
  return { ok: true, graph: { count: n, base, directed, edges } };
}

function shorten(row: string[]): string {
  const text = row.join(" ");
  return text.length > 30 ? `${text.slice(0, 30)}…` : text;
}
