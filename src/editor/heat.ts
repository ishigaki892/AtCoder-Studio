// 行ごとの実行回数（kp。Phase 53。D-290）。行の背景に 5 段の色、行末に回数を出す。
// 回数は測ったときの行のものなので、編集したら消す（App.tsx も、測ったときの文書と同じときだけ渡す）
import { StateEffect, StateField, type EditorState, type Text } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import type { LineCount } from "../ipc/run";

// 色の段（0 = 少ない 〜 4 = 多い）。kpc の profile::heat と同じ決め方：最大の回数との比の対数で分ける
// （回数そのものの比だと、いちばん多い行のほかが、すべて同じ色になるため）。1 回以下は、いつもいちばん少ない段
export function heatLevel(count: number, max: number): number {
  if (count <= 1 || max <= 1) {
    return 0;
  }
  return Math.min(4, Math.floor((Math.log(count) / Math.log(max)) * 5));
}

export function countText(count: number): string {
  return `${count.toLocaleString("ja-JP")} 回`;
}

// いちばん多い行（同じ回数なら先の行）。行がなければ null
export function hottest(lines: readonly LineCount[]): LineCount | null {
  return lines.reduce<LineCount | null>((best, item) => (best === null || item.count > best.count ? item : best), null);
}

class CountWidget extends WidgetType {
  constructor(readonly count: number) {
    super();
  }

  eq(other: CountWidget) {
    return other.count === this.count;
  }

  toDOM() {
    const span = document.createElement("span");
    span.className = "cm-heat-count";
    span.textContent = countText(this.count);
    return span;
  }
}

const levelMarks = [0, 1, 2, 3, 4].map((level) => Decoration.line({ class: `cm-heat-${level}` }));

type Shown = { lines: readonly LineCount[] | null; decorations: DecorationSet };
const NOTHING: Shown = { lines: null, decorations: Decoration.none };

function build(doc: Text, lines: readonly LineCount[]): DecorationSet {
  const max = hottest(lines)?.count ?? 0;
  const ranges = [];
  for (const { line: number, count } of lines) {
    if (number < 1 || number > doc.lines) {
      continue;
    }
    const line = doc.line(number);
    // 一度も通らなかった行は、色を付けずに「0 回」だけを出す
    if (count > 0) {
      ranges.push(levelMarks[heatLevel(count, max)].range(line.from));
    }
    // 診断のメッセージ（errorLens。side 1000）より左に出す
    ranges.push(Decoration.widget({ widget: new CountWidget(count), side: 500 }).range(line.to));
  }
  return Decoration.set(ranges, true);
}

const setHeat = StateEffect.define<readonly LineCount[] | null>();

export const heatField = StateField.define<Shown>({
  create: () => NOTHING,
  update(shown, tr) {
    let next = tr.docChanged ? NOTHING : shown;
    for (const effect of tr.effects) {
      if (effect.is(setHeat)) {
        next = effect.value ? { lines: effect.value, decorations: build(tr.state.doc, effect.value) } : NOTHING;
      }
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field, (shown) => shown.decorations),
});

// 回数を出す（null なら消す）効果。今と同じなら null
export function heatEffect(state: EditorState, lines: readonly LineCount[] | null) {
  const shown = state.field(heatField, false);
  return shown === undefined || shown.lines === lines ? null : setHeat.of(lines);
}
