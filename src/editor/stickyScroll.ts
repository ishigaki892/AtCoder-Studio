// エディタの上端に固定する行（VS Code の sticky scroll にあたる表示。D-293）
//
// - 1 行目の上の、押せる文字の行（codeLens.ts）：下へスクロールしても、いちばん上に残す
// - 見えている先頭の行を囲む関数・クラスなどと、for・if などのブロックの先頭の行。押すと、その行へ移る
//
// エディタの上に重ねて出すだけで、文書の高さは変えない
import { syntaxTree } from "@codemirror/language";
import type { Extension } from "@codemirror/state";
import { EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { highlightTree, tagHighlighter } from "@lezer/highlight";
import { lensField, lensRow, type LensItem } from "./codeLens";
import { scopesAt } from "./scopes";
import { SYNTAX_COLORS } from "./syntaxColors";

// 固定する先頭の行の数の上限（外側から）
const MAX_ROWS = 5;
// 色を調べる、1 行の長さの上限
const MAX_LENGTH = 400;

const highlighter = tagHighlighter(SYNTAX_COLORS.map(({ tag, variable }) => ({ tag, class: variable })));

type Row = { number: number; from: number };
type Frame = {
  top: number;
  width: number;
  lens: readonly LensItem[];
  rows: Row[];
  // 行番号の右端と、コードの左端（スクロールする領域の左端から）
  numberRight: number;
  textLeft: number;
  scrollLeft: number;
  lineHeight: number;
};

// 1 行目の上の行が、上に隠れる（または、ちょうど上端にある）か
const lensStuck = (view: EditorView) => view.scrollDOM.scrollTop >= view.documentPadding.top;

function lensOf(view: EditorView): readonly LensItem[] {
  return view.state.field(lensField, false)?.items ?? [];
}

class StickyScroll {
  private readonly dom = document.createElement("div");
  // 前に描いたもの。同じなら DOM を作り直さない（スクロールのたびに呼ばれるため）
  private drawn = "";

  constructor(
    private readonly view: EditorView,
    private readonly kp: boolean,
  ) {
    this.dom.className = "cm-sticky";
    this.dom.hidden = true;
    this.dom.addEventListener("wheel", this.onWheel, { passive: false });
    // 押しても、エディタからフォーカスを移さない
    this.dom.addEventListener("mousedown", (event) => event.preventDefault());
    view.scrollDOM.addEventListener("scroll", this.refresh, { passive: true });
    view.dom.appendChild(this.dom);
    this.refresh();
  }

  update(update: ViewUpdate) {
    if (update.transactions.length > 0 || update.geometryChanged || update.viewportChanged) {
      this.refresh();
    }
  }

  destroy() {
    this.view.scrollDOM.removeEventListener("scroll", this.refresh);
    this.dom.remove();
  }

  private readonly refresh = () => {
    this.view.requestMeasure({ key: this, read: () => this.measure(), write: (frame) => this.draw(frame) });
  };

  private measure(): Frame {
    const { view } = this;
    const scroller = view.scrollDOM;
    const left = scroller.getBoundingClientRect().left;
    const lineHeight = view.defaultLineHeight;
    const lens = lensStuck(view) ? lensOf(view) : [];
    const numbers = view.dom.querySelector(".cm-lineNumbers")?.getBoundingClientRect();
    const gutters = view.dom.querySelector(".cm-gutters")?.getBoundingClientRect();
    return {
      top: scroller.offsetTop,
      width: scroller.clientWidth,
      lens,
      rows: this.rows(scroller.scrollTop - view.documentPadding.top, lens.length > 0 ? 1 : 0, lineHeight),
      numberRight: numbers ? numbers.right - left : 0,
      textLeft: gutters ? gutters.right - left : 0,
      scrollLeft: scroller.scrollLeft,
      lineHeight,
    };
  }

  // 固定する行。外側から順に、「先頭の行が隠れていて、終わりの行がまだ見えている」ものを積む
  private rows(scrollTop: number, lensRows: number, lineHeight: number): Row[] {
    const { view } = this;
    const { doc } = view.state;
    const rows: Row[] = [];
    if (scrollTop < 0) {
      return rows;
    }
    for (;;) {
      // 固定した行のすぐ下（文書の上端から）
      const edge = scrollTop + (lensRows + rows.length) * lineHeight;
      const at = view.lineBlockAtHeight(edge + 1).from;
      // 空白の行の始まりは、外側の節に入ることがあるので、字のあるところで調べる
      const line = doc.lineAt(at);
      const scope = scopesAt(view.state, line.from + (/\S/.exec(line.text)?.index ?? 0), this.kp)
        .map(({ from, to }) => ({ header: doc.lineAt(from), to }))
        // 同じ行から始まるものは 1 つにする
        .filter(({ header }, i, all) => i === 0 || header.number !== all[i - 1].header.number)[rows.length];
      if (
        !scope ||
        rows.length === MAX_ROWS ||
        view.lineBlockAt(scope.header.from).top >= edge ||
        view.lineBlockAt(scope.to).bottom <= edge + lineHeight
      ) {
        return rows;
      }
      rows.push({ number: scope.header.number, from: scope.header.from });
    }
  }

  private draw(frame: Frame) {
    const { dom, view } = this;
    const { doc } = view.state;
    const texts = frame.rows.map((row) => (row.from <= doc.length ? doc.lineAt(row.from).text.slice(0, MAX_LENGTH) : ""));
    // 構文の木は後から進むので、長さも比べる
    const key = JSON.stringify([frame, texts, syntaxTree(view.state).length]);
    if (key === this.drawn) {
      return;
    }
    this.drawn = key;
    dom.hidden = frame.lens.length === 0 && frame.rows.length === 0;
    dom.style.top = `${frame.top}px`;
    dom.style.width = `${frame.width}px`;
    const children: HTMLElement[] = [];
    if (frame.lens.length > 0) {
      const lens = lensRow(frame.lens);
      lens.style.marginLeft = `${frame.textLeft}px`;
      children.push(lens);
    }
    for (const row of frame.rows) {
      children.push(this.line(row, frame));
    }
    dom.replaceChildren(...children);
  }

  private line(row: Row, frame: Frame): HTMLElement {
    const line = document.createElement("div");
    line.className = "cm-sticky-line";
    line.style.height = `${frame.lineHeight}px`;
    line.title = `${row.number} 行目へ移ります`;
    line.addEventListener("click", () => {
      const at = Math.min(row.from, this.view.state.doc.length);
      this.view.dispatch({ selection: { anchor: at }, effects: EditorView.scrollIntoView(at, { y: "start" }) });
      this.view.focus();
    });
    const number = document.createElement("span");
    number.className = "cm-sticky-number";
    number.style.width = `${frame.numberRight}px`;
    number.textContent = String(row.number);
    const clip = document.createElement("span");
    clip.className = "cm-sticky-clip";
    clip.style.left = `${frame.textLeft}px`;
    const text = document.createElement("span");
    text.className = "cm-sticky-text";
    text.style.transform = `translateX(${-frame.scrollLeft}px)`;
    this.paint(text, row.from);
    clip.append(text);
    line.append(number, clip);
    return line;
  }

  // 行の文字を、エディタと同じ構文の色で入れる
  private paint(parent: HTMLElement, from: number) {
    const { state } = this.view;
    const line = state.doc.lineAt(Math.min(from, state.doc.length));
    const end = Math.min(line.to, line.from + MAX_LENGTH);
    let pos = line.from;
    const add = (to: number, variable: string | null) => {
      if (to > pos) {
        const span = document.createElement("span");
        span.textContent = state.doc.sliceString(pos, to);
        if (variable) {
          span.style.color = `var(${variable})`;
        }
        parent.append(span);
        pos = to;
      }
    };
    highlightTree(
      syntaxTree(state),
      highlighter,
      (start, to, classes) => {
        add(start, null);
        add(Math.min(to, end), classes.split(" ")[0]);
      },
      line.from,
      end,
    );
    add(end, null);
  }

  // 上でのホイールは、エディタのスクロールに回す（行・ページ単位の値は px にする）
  private readonly onWheel = (event: WheelEvent) => {
    event.preventDefault();
    const scroller = this.view.scrollDOM;
    const unit = event.deltaMode === 1 ? this.view.defaultLineHeight : event.deltaMode === 2 ? scroller.clientHeight : 1;
    scroller.scrollBy({ top: event.deltaY * unit, left: event.deltaX * unit });
  };
}

// kp は、構文の木がないファイル（.kp）か
export function stickyScroll(kp: boolean): Extension {
  return [
    ViewPlugin.define((view) => new StickyScroll(view, kp)),
    // カーソルの行・移った先の行が、固定した行の下に隠れないようにする
    EditorView.scrollMargins.of((view) => {
      const { state } = view;
      const { head } = state.selection.main;
      const line = state.doc.lineAt(head);
      const headers = new Set(scopesAt(state, head, kp).map(({ from }) => state.doc.lineAt(from).number));
      headers.delete(line.number);
      const rows = Math.min(headers.size, MAX_ROWS) + (lensOf(view).length > 0 ? 1 : 0);
      return rows > 0 ? { top: rows * view.defaultLineHeight } : null;
    }),
  ];
}
