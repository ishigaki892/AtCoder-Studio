// コードの 1 行目の上に出す、押せる文字の行（VS Code の CodeLens と同じ見せ方。D-292）。
// 表示だけで、文書の中身・行番号は変わらない。出すものは App.tsx が決め、押されたら id を知らせる
import { StateEffect, StateField, type EditorState } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";

export type LensId = "random" | "interactive" | "complexity" | "profile" | "cpp";
export type LensItem = {
  id: LensId;
  label: string;
  // マウスを乗せたときの説明。押せないときは、その理由
  title: string;
  disabled: boolean;
};

let onPress: ((id: LensId) => void) | null = null;

// 押されたときに知らせる先（Editor.tsx が置く）
export function setLensHandler(handler: ((id: LensId) => void) | null) {
  onPress = handler;
}

class LensWidget extends WidgetType {
  constructor(
    readonly items: readonly LensItem[],
    readonly key: string,
  ) {
    super();
  }

  eq(other: LensWidget) {
    return other.key === this.key;
  }

  get estimatedHeight() {
    return 20;
  }

  toDOM() {
    const row = document.createElement("div");
    row.className = "cm-code-lens";
    this.items.forEach((item, i) => {
      if (i > 0) {
        row.append(" | ");
      }
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = item.label;
      button.title = item.title;
      // 押せないときも説明が出るように、disabled にはしない（D-023）
      button.setAttribute("aria-disabled", String(item.disabled));
      // 押しても、カーソルと入力の場所を動かさない
      button.addEventListener("mousedown", (event) => event.preventDefault());
      button.addEventListener("click", () => {
        if (!item.disabled) {
          onPress?.(item.id);
        }
      });
      row.append(button);
    });
    return row;
  }

  ignoreEvent() {
    return true;
  }
}

type Shown = { key: string; decorations: DecorationSet };
const NOTHING: Shown = { key: "[]", decorations: Decoration.none };

const setLens = StateEffect.define<readonly LensItem[]>();

export const lensField = StateField.define<Shown>({
  create: () => NOTHING,
  update(shown, tr) {
    let next = shown;
    for (const effect of tr.effects) {
      if (effect.is(setLens)) {
        next = build(effect.value);
      }
    }
    // 先頭に書き足しても、いつも文書の先頭に置く
    return next === shown && tr.docChanged && shown !== NOTHING
      ? { key: shown.key, decorations: atTop(shown.decorations) }
      : next;
  },
  provide: (field) => EditorView.decorations.from(field, (shown) => shown.decorations),
});

function build(items: readonly LensItem[]): Shown {
  if (items.length === 0) {
    return NOTHING;
  }
  const key = JSON.stringify(items);
  const widget = Decoration.widget({ widget: new LensWidget(items, key), block: true, side: -1 });
  return { key, decorations: Decoration.set(widget.range(0)) };
}

function atTop(decorations: DecorationSet): DecorationSet {
  const value = decorations.iter().value;
  return value ? Decoration.set(value.range(0)) : decorations;
}

// 出すものを変える効果。今と同じなら null
export function lensEffect(state: EditorState, items: readonly LensItem[]) {
  const shown = state.field(lensField, false);
  return shown === undefined || shown.key === JSON.stringify(items) ? null : setLens.of(items);
}
