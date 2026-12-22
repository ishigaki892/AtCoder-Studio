// 意味による色分け（Phase 51。D-287）。.kp のタブだけ
//
// kpc lsp の textDocument/semanticTokens/full が返す種類（function・method・variable など）に、色を割り当てて重ねる。
// 種類の番号と名前の対応は、サーバーが initialize で知らせる凡例（legend）から読む。割り当てのない種類（operator・label など）と、
// kpc が返さないもの（コメント・括弧。応答の前と、サーバーが動いていないとき）は、字句の色分け（kpLanguage.ts）のまま。
// @codemirror/lsp-client 6.3.0 には意味による色分けがないので、インレイヒント（inlayHints.ts）と同じ形で書く
import { Prec, StateEffect, StateField, type Range, type Text } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { LSPPlugin, type LSPClientExtension } from "@codemirror/lsp-client";
import { isKpPath } from "./language";

// 要求するまでの待ち時間（編集が続いている間は待つ）
const REQUEST_DELAY_MS = 200;

// 種類 → 色（tokens.css の --syntax-*）
const TYPE_COLORS: Record<string, string> = {
  comment: "comment",
  keyword: "keyword",
  type: "type",
  struct: "type",
  enum: "type",
  number: "number",
  string: "string",
  function: "function",
  method: "function",
  variable: "variable",
  parameter: "variable",
  property: "variable",
  enumMember: "constant",
};

const COLORS = [...new Set(Object.values(TYPE_COLORS))];
const marks = new Map(COLORS.map((color) => [color, Decoration.mark({ class: `cm-semantic-${color}` })]));

// 定数の色にするもの：const で宣言した名前（readonly と global）と、INF などの組み込みの定数（readonly と defaultLibrary）。
// 仮引数・for の変数も readonly だが、global・defaultLibrary が付かないので、変数の色のまま
function colorOf(type: string | undefined, modifiers: ReadonlySet<string>): string | undefined {
  if (
    type === "variable" &&
    modifiers.has("readonly") &&
    (modifiers.has("global") || modifiers.has("defaultLibrary"))
  ) {
    return "constant";
  }
  return type === undefined ? undefined : TYPE_COLORS[type];
}

type Legend = { tokenTypes: string[]; tokenModifiers: string[] };

// 応答（5 つずつの差分の数）を、文書の位置の飾りにする。読めない・文書からはみ出すものがあれば、そこで止める
export function decodeTokens(data: readonly unknown[], legend: Legend, doc: Text): Range<Decoration>[] {
  const ranges: Range<Decoration>[] = [];
  let line = 0;
  let character = 0;
  for (let i = 0; i + 4 < data.length; i += 5) {
    const token = data.slice(i, i + 5);
    if (!token.every((value): value is number => Number.isInteger(value) && (value as number) >= 0)) {
      break;
    }
    const [lineDelta, charDelta, length, type, bits] = token;
    character = lineDelta > 0 ? charDelta : character + charDelta;
    line += lineDelta;
    if (line >= doc.lines) {
      break;
    }
    const at = doc.line(line + 1);
    const from = at.from + character;
    const to = from + length;
    if (to > at.to) {
      break;
    }
    const modifiers = new Set(legend.tokenModifiers.filter((_, bit) => (bits >> bit) & 1));
    const mark = marks.get(colorOf(legend.tokenTypes[type], modifiers) ?? "");
    if (mark && from < to) {
      ranges.push(mark.range(from, to));
    }
  }
  return ranges;
}

const setTokens = StateEffect.define<DecorationSet>();

// 編集した所は位置を写して残し、次の応答で入れ替える（ちらつきを抑える）
const tokenField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    value = value.map(tr.changes);
    for (const effect of tr.effects) {
      if (effect.is(setTokens)) {
        value = effect.value;
      }
    }
    return value;
  },
  // 字句の色分けより内側に置く（内側の色が見える）
  provide: (field) => Prec.highest(EditorView.decorations.from(field)),
});

const tokenPlugin = ViewPlugin.fromClass(
  class {
    private timer: ReturnType<typeof setTimeout> | undefined;
    // 要求を予約し直すたびに進め、古い応答を捨てる
    private serial = 0;

    constructor(readonly view: EditorView) {
      this.schedule(0);
    }

    update(update: ViewUpdate) {
      if (update.docChanged) {
        this.schedule(REQUEST_DELAY_MS);
      }
    }

    destroy() {
      this.serial++;
      clearTimeout(this.timer);
    }

    private schedule(delay: number) {
      this.serial++;
      clearTimeout(this.timer);
      this.timer = setTimeout(() => void this.request(), delay);
    }

    private async request() {
      const { view, serial } = this;
      const plugin = LSPPlugin.get(view);
      if (!plugin || !isKpPath(plugin.uri)) {
        return;
      }
      const { client, uri } = plugin;
      // 開いた直後は、サーバーの初期化がまだのことがある。終わるまで凡例が分からないので待つ
      try {
        await client.initializing;
      } catch {
        return; // 起動の失敗は、状態の表示（lsp.ts）が知らせる
      }
      if (serial !== this.serial) {
        return;
      }
      const legend = client.serverCapabilities?.semanticTokensProvider?.legend;
      if (!legend) {
        return;
      }
      client.sync();
      const doc = view.state.doc;
      try {
        const response = await client.request<unknown, { data?: unknown } | null>("textDocument/semanticTokens/full", {
          textDocument: { uri },
        });
        if (serial !== this.serial || view.state.doc !== doc || !Array.isArray(response?.data)) {
          return;
        }
        view.dispatch({ effects: setTokens.of(Decoration.set(decodeTokens(response.data, legend, doc), true)) });
      } catch (e) {
        console.warn("[kpc] 意味による色分けを取得できません", e);
      }
    }
  },
);

const tokenTheme = EditorView.baseTheme(
  Object.fromEntries(COLORS.map((color) => [`.cm-semantic-${color}`, { color: `var(--syntax-${color})` }])),
);

export function semanticTokens(): LSPClientExtension {
  return {
    clientCapabilities: {
      textDocument: {
        semanticTokens: {
          dynamicRegistration: false,
          requests: { full: true },
          tokenTypes: Object.keys(TYPE_COLORS),
          tokenModifiers: ["declaration", "readonly", "mutable", "global", "defaultLibrary"],
          formats: ["relative"],
          multilineTokenSupport: false,
        },
      },
    },
    editorExtension: [tokenField, tokenPlugin, tokenTheme],
  };
}
