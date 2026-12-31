// 行ごとの実行回数（kp。Phase 53。D-290）。行の背景に 5 段の色、行末に回数を出す。
// 回数は測ったときの行のものなので、編集したら消す（App.tsx も、測ったときの文書と同じときだけ渡す）
import { StateEffect, StateField, type EditorState, type Text } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import type { LineCount, Profiled, SlowLine } from "../ipc/run";

// エディタに出すもの：行ごとの回数と、遅い書き方の行
export type Heat = Pick<Profiled, "lines" | "slow">;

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

// 触った要素の数。「18.0 億個」「1,200 万個」
export function itemsText(items: number): string {
  return items >= 1e8 ? `${(items / 1e8).toFixed(1)} 億個` : `${Math.round(items / 1e4).toLocaleString("ja-JP")} 万個`;
}

// 遅い書き方の説明（直し方を除く）
export function slowText({ what, why, calls, items }: SlowLine): string {
  return `\`${what}\` は${why}（${countText(calls)}で合計 ${itemsText(items)}）`;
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

class SlowWidget extends WidgetType {
  readonly text: string;

  constructor(slow: SlowLine) {
    super();
    this.text = `遅い書き方：${slowText(slow)}。直し方：${slow.fix}`;
  }

  eq(other: SlowWidget) {
    return other.text === this.text;
  }

  toDOM() {
    const span = document.createElement("span");
    span.className = "cm-heat-slow";
    span.textContent = this.text;
    span.title = this.text;
    return span;
  }
}

const levelMarks = [0, 1, 2, 3, 4].map((level) => Decoration.line({ class: `cm-heat-${level}` }));

type Shown = { heat: Heat | null; decorations: DecorationSet };
const NOTHING: Shown = { heat: null, decorations: Decoration.none };

function build(doc: Text, { lines, slow }: Heat): DecorationSet {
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
  // 回数と、診断のメッセージの間に出す
  for (const item of slow) {
    if (item.line >= 1 && item.line <= doc.lines) {
      ranges.push(Decoration.widget({ widget: new SlowWidget(item), side: 600 }).range(doc.line(item.line).to));
    }
  }
  return Decoration.set(ranges, true);
}

const setHeat = StateEffect.define<Heat | null>();

export const heatField = StateField.define<Shown>({
  create: () => NOTHING,
  update(shown, tr) {
    let next = tr.docChanged ? NOTHING : shown;
    for (const effect of tr.effects) {
      if (effect.is(setHeat)) {
        next = effect.value ? { heat: effect.value, decorations: build(tr.state.doc, effect.value) } : NOTHING;
      }
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field, (shown) => shown.decorations),
});

// 回数を出す（null なら消す）効果。今と同じなら null
export function heatEffect(state: EditorState, heat: Heat | null) {
  const shown = state.field(heatField, false);
  return shown === undefined || shown.heat === heat ? null : setHeat.of(heat);
}
