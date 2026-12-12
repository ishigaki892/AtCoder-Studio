// ミニマップ（VS Code の minimap にあたる表示。D-279）
//
// - エディタの右に、文書を縮めて描く。1 行を 2px、1 文字を 1px の塊にし、色は構文の色（syntaxColors.ts）
// - 今エディタに見えている範囲を、半透明の帯（スライダー）で示す。ミニマップを押すと、押した行が真ん中に来るように
//   スクロールする。押したまま上下に動かすと、帯を引いてスクロールする。ミニマップの上のホイールは、エディタのスクロールに回す
// - 文書がミニマップの高さに入りきらないときは、ミニマップもエディタのスクロールに合わせて動かす（VS Code と同じ）
// - エラー・警告のある行と、選んでいる範囲・カーソルの行に色を付ける
// - 折りたたんだ範囲は、エディタと同じく 1 行にする（行の位置は、エディタの行の高さの情報〔lineBlockAt〕から取る）
// - 右上の「›」のボタンで畳み、畳んだあとの細い帯の「‹」のボタンで開く。開いているかはすべてのタブで共通で、
//   App.tsx が state.json に残す（setMinimapOpen・setMinimapToggle）
// - 描くのは、ミニマップに見えている行だけ。1 行のうち色を調べるのも、幅に入る分の少し先まで（大きなファイルでも重くしないため）
import { syntaxTree } from "@codemirror/language";
import { forEachDiagnostic } from "@codemirror/lint";
import { ViewPlugin, type EditorView, type ViewUpdate } from "@codemirror/view";
import { highlightTree, tagHighlighter } from "@lezer/highlight";
import { SYNTAX_COLORS } from "./syntaxColors";

// 開いているときの幅と、畳んだときの帯の幅（px。帯はボタン〔幅 18px〕が入る幅）
const WIDTH = 80;
const RAIL = 24;
// 1 行の高さ・1 文字の幅・左の余白（px）。塊の高さは行の高さより少し低くし、行の間を空ける
const LINE = 2;
const CHAR = 1;
const PAD = 4;
const BLOCK = 1.5;
// タブを何文字分にするか（エディタのインデントの幅と同じ）
const TAB = 4;
// 1 行のうち、色を調べる文字数の上限（幅に入るのは 76 文字ほど）
const SCAN = 256;

// 構文の木から、色の変数の名前を「クラス」として受け取る
const highlighter = tagHighlighter(SYNTAX_COLORS.map(({ tag, variable }) => ({ tag, class: variable })));

// 描くのに使う色の変数（構文の色のほか）
const OTHER_COLORS = [
  "--fg-default",
  "--bg-selection",
  "--lens-error",
  "--lens-warning",
  "--minimap-slider",
  "--minimap-slider-hover",
];

// 開いているか（すべてのタブで共通）と、ボタンで切り替えたときに知らせる先
let open = true;
let onToggle: ((open: boolean) => void) | null = null;
// 今あるミニマップ（エディタは 1 つだが、タブを切り替えるたびに作り直される）
const live = new Set<Minimap>();

// 開く・畳む（App.tsx の値。state.json から読んだときと、ボタンで変えたとき）
export function setMinimapOpen(next: boolean) {
  if (open === next) {
    return;
  }
  open = next;
  for (const minimap of live) {
    minimap.applyOpen();
    minimap.refresh();
  }
}

// ボタンで開く・畳むときに知らせる先（Editor.tsx が置く）。なければ、ここで切り替える
export function setMinimapToggle(handler: ((open: boolean) => void) | null) {
  onToggle = handler;
}

// 描く前に測るもの。行の位置（lineBlockAt など）は、CodeMirror の決まりで書く段階には読めないので、ここで集める
type Frame = {
  // スクロールする領域の上端（エディタの上端から。検索の欄などが上にあれば、その下）と、見えている高さ
  top: number;
  height: number;
  dpr: number;
  colors: Map<string, string>;
  geometry: Geometry;
  // ミニマップに見えている行（折りたたんだ範囲は 1 つ）の、先頭の位置とミニマップの y
  rows: { from: number; y: number }[];
  // 選んでいる範囲とカーソルの行、エラー・警告のある行の、ミニマップの y
  selections: { top: number; bottom: number }[];
  marks: { y: number; error: boolean }[];
};

// 描いたときの位置の関係（マウスの処理で使う）。scale はエディタの 1px がミニマップの何 px か、
// offset はミニマップ自身のスクロール量、travel は帯が動ける長さ
type Geometry = {
  scale: number;
  offset: number;
  travel: number;
  maxScroll: number;
  sliderTop: number;
  sliderHeight: number;
  clientHeight: number;
};

class Minimap {
  private readonly dom = document.createElement("div");
  private readonly canvas = document.createElement("canvas");
  private readonly button = document.createElement("button");
  private geometry: Geometry | null = null;
  private hover = false;
  private drag: { startY: number; startScroll: number } | null = null;

  constructor(private readonly view: EditorView) {
    this.dom.className = "cm-minimap";
    this.canvas.className = "cm-minimap-canvas";
    this.canvas.setAttribute("aria-hidden", "true");
    this.button.type = "button";
    this.button.className = "cm-minimap-toggle";
    // 押しても、エディタからフォーカスを移さない
    this.button.addEventListener("mousedown", (event) => event.preventDefault());
    this.button.addEventListener("click", this.toggle);
    this.canvas.addEventListener("mousedown", this.onMouseDown);
    this.canvas.addEventListener("mouseenter", this.onEnter);
    this.canvas.addEventListener("mouseleave", this.onLeave);
    this.dom.addEventListener("wheel", this.onWheel, { passive: false });
    view.scrollDOM.addEventListener("scroll", this.onScroll, { passive: true });
    this.dom.append(this.canvas, this.button);
    view.dom.appendChild(this.dom);
    this.applyOpen();
    live.add(this);
    this.refresh();
  }

  // 文書・選択・診断・構文の木（取引で届く）や、寸法・見えている範囲が変わったら描き直す
  update(update: ViewUpdate) {
    if (update.transactions.length > 0 || update.viewportChanged || update.geometryChanged || update.heightChanged) {
      this.refresh();
    }
  }

  destroy() {
    this.endDrag();
    this.view.scrollDOM.removeEventListener("scroll", this.onScroll);
    this.view.scrollDOM.style.marginRight = "";
    this.dom.remove();
    live.delete(this);
  }

  // 開いているかを、幅・ボタンに入れる。エディタのスクロールする領域は、ミニマップ（または帯）の分だけ右を空ける
  applyOpen() {
    const width = open ? WIDTH : RAIL;
    this.dom.classList.toggle("cm-minimap-closed", !open);
    this.dom.style.width = `${width}px`;
    this.view.scrollDOM.style.marginRight = `${width}px`;
    this.canvas.style.display = open ? "" : "none";
    const label = open ? "ミニマップを畳む" : "ミニマップを開く";
    this.button.replaceChildren(chevron(open ? "M3.5 1.5 7 5 3.5 8.5" : "M6.5 1.5 3 5 6.5 8.5"));
    this.button.title = label;
    this.button.setAttribute("aria-label", label);
    this.button.setAttribute("aria-expanded", String(open));
    if (!open) {
      this.endDrag();
      this.geometry = null;
    }
  }

  // 描き直しを頼む（同じフレームの中の頼みは 1 つにまとまる）
  refresh() {
    this.view.requestMeasure({ key: this, read: (view) => this.measure(view), write: (frame) => this.draw(frame) });
  }

  private measure(view: EditorView): Frame {
    const style = getComputedStyle(view.dom);
    const colors = new Map<string, string>();
    for (const name of [...SYNTAX_COLORS.map((rule) => rule.variable), ...OTHER_COLORS]) {
      colors.set(name, style.getPropertyValue(name).trim());
    }
    const scroller = view.scrollDOM;
    const height = scroller.clientHeight;
    const scrollTop = scroller.scrollTop;
    const paddingTop = view.documentPadding.top;

    // 位置の関係。文書がミニマップに入りきらなければ、エディタのスクロールの割合でミニマップもスクロールする
    const scale = LINE / view.defaultLineHeight;
    const maxScroll = Math.max(0, scroller.scrollHeight - height);
    const contentHeight = scroller.scrollHeight * scale;
    const offset = contentHeight > height && maxScroll > 0 ? (scrollTop / maxScroll) * (contentHeight - height) : 0;
    const sliderHeight = height * scale;
    const geometry: Geometry = {
      scale,
      offset,
      travel: Math.min(contentHeight, height) - sliderHeight,
      maxScroll,
      sliderTop: scrollTop * scale - offset,
      sliderHeight,
      clientHeight: height,
    };
    // 文書の中の高さ（文書の上端から）を、ミニマップの y にする
    const yOf = (top: number) => (top + paddingTop) * scale - offset;

    const state = view.state;
    const doc = state.doc;
    const rows: Frame["rows"] = [];
    if (open) {
      let pos = view.lineBlockAtHeight(Math.max(0, offset / scale - paddingTop)).from;
      while (pos <= doc.length) {
        const block = view.lineBlockAt(pos);
        const y = yOf(block.top);
        if (y > height) {
          break;
        }
        rows.push({ from: block.from, y });
        pos = block.to + 1;
      }
    }
    const selections = open
      ? state.selection.ranges.map((range) => ({
          top: yOf(view.lineBlockAt(range.from).top),
          bottom: yOf(view.lineBlockAt(range.to).bottom),
        }))
      : [];
    const marks: Frame["marks"] = [];
    if (open) {
      forEachDiagnostic(state, (diagnostic, from) => {
        if (diagnostic.severity === "error" || diagnostic.severity === "warning") {
          const y = yOf(view.lineBlockAt(Math.min(from, doc.length)).top);
          if (y + LINE >= 0 && y <= height) {
            marks.push({ y, error: diagnostic.severity === "error" });
          }
        }
      });
    }
    return {
      top: scroller.offsetTop,
      height,
      dpr: window.devicePixelRatio || 1,
      colors,
      geometry,
      rows,
      selections,
      marks,
    };
  }

  private draw(frame: Frame) {
    this.dom.style.top = `${frame.top}px`;
    this.dom.style.height = `${frame.height}px`;
    if (!open) {
      return;
    }
    const { view, canvas } = this;
    const width = WIDTH;
    const height = frame.height;
    const pixelWidth = Math.round(width * frame.dpr);
    const pixelHeight = Math.round(height * frame.dpr);
    if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
      canvas.width = pixelWidth;
      canvas.height = pixelHeight;
    }
    canvas.style.width = `${width}px`;
    canvas.style.height = `${height}px`;
    const context = canvas.getContext("2d");
    if (!context) {
      return;
    }
    context.setTransform(frame.dpr, 0, 0, frame.dpr, 0, 0);
    context.clearRect(0, 0, width, height);
    this.geometry = frame.geometry;
    const color = (name: string) => frame.colors.get(name) || "#808080";

    // 選んでいる範囲と、カーソルの行
    context.globalAlpha = 1;
    context.fillStyle = color("--bg-selection");
    for (const { top, bottom } of frame.selections) {
      if (bottom >= 0 && top <= height) {
        context.fillRect(0, top, width, Math.max(LINE, bottom - top));
      }
    }

    // エラー・警告のある行。重なったらエラーの色を上にする
    context.globalAlpha = 0.55;
    for (const error of [false, true]) {
      context.fillStyle = color(error ? "--lens-error" : "--lens-warning");
      for (const mark of frame.marks) {
        if (mark.error === error) {
          context.fillRect(0, mark.y, width, LINE);
        }
      }
    }

    // 文字。空白は空け、同じ色が続く文字は 1 つの塊にする
    context.globalAlpha = 0.85;
    const doc = view.state.doc;
    const tree = syntaxTree(view.state);
    const plain = color("--fg-default");
    const columns = Math.floor((width - PAD) / CHAR);
    for (const { from: rowFrom, y } of frame.rows) {
      if (rowFrom > doc.length) {
        continue;
      }
      const line = doc.lineAt(rowFrom);
      const end = Math.min(line.to, line.from + SCAN);
      const spans: { from: number; to: number; color: string }[] = [];
      highlightTree(
        tree,
        highlighter,
        (from, to, classes) => spans.push({ from, to, color: color(classes.split(" ")[0]) }),
        line.from,
        end,
      );
      const text = doc.sliceString(line.from, end);
      let column = 0;
      let span = 0;
      let runStart = -1;
      let runColor = "";
      const flush = () => {
        if (runStart >= 0) {
          context.fillStyle = runColor;
          context.fillRect(PAD + runStart * CHAR, y, (Math.min(column, columns) - runStart) * CHAR, BLOCK);
          runStart = -1;
        }
      };
      for (let index = 0; index < text.length && column < columns; index++) {
        const code = text.charCodeAt(index);
        if (code === 9) {
          flush();
          column = (Math.floor(column / TAB) + 1) * TAB;
          continue;
        }
        // 全角の文字（日本語など）は 2 文字分
        const charWidth = code >= 0x2e80 ? 2 : 1;
        if (code === 32 || code === 0x3000) {
          flush();
          column += charWidth;
          continue;
        }
        const at = line.from + index;
        while (span < spans.length && spans[span].to <= at) {
          span++;
        }
        const tint = span < spans.length && spans[span].from <= at ? spans[span].color : plain;
        if (runStart < 0 || tint !== runColor) {
          flush();
          runStart = column;
          runColor = tint;
        }
        column += charWidth;
      }
      flush();
    }

    // 今エディタに見えている範囲
    context.globalAlpha = 1;
    context.fillStyle = color(this.hover || this.drag ? "--minimap-slider-hover" : "--minimap-slider");
    context.fillRect(0, frame.geometry.sliderTop, width, frame.geometry.sliderHeight);
  }

  private readonly toggle = () => {
    if (onToggle) {
      onToggle(!open);
    } else {
      setMinimapOpen(!open);
    }
  };

  // 押したところが帯の外なら、その行が真ん中に来るようにスクロールする。そのあと、離すまで帯を引く
  private readonly onMouseDown = (event: MouseEvent) => {
    const geometry = this.geometry;
    if (event.button !== 0 || !geometry) {
      return;
    }
    event.preventDefault();
    const scroller = this.view.scrollDOM;
    const y = event.clientY - this.canvas.getBoundingClientRect().top;
    if (y < geometry.sliderTop || y > geometry.sliderTop + geometry.sliderHeight) {
      scroller.scrollTop = (y + geometry.offset) / geometry.scale - geometry.clientHeight / 2;
    }
    this.drag = { startY: event.clientY, startScroll: scroller.scrollTop };
    window.addEventListener("mousemove", this.onMouseMove);
    window.addEventListener("mouseup", this.onMouseUp);
    this.refresh();
  };

  // 帯を動かした長さを、エディタのスクロールの長さにする（帯が端から端まで動くと、文書の先頭から末尾まで）
  private readonly onMouseMove = (event: MouseEvent) => {
    const geometry = this.geometry;
    const drag = this.drag;
    if (!geometry || !drag || geometry.travel <= 0 || geometry.maxScroll <= 0) {
      return;
    }
    this.view.scrollDOM.scrollTop =
      drag.startScroll + ((event.clientY - drag.startY) * geometry.maxScroll) / geometry.travel;
  };

  private readonly onMouseUp = () => {
    this.endDrag();
    this.refresh();
  };

  private endDrag() {
    this.drag = null;
    window.removeEventListener("mousemove", this.onMouseMove);
    window.removeEventListener("mouseup", this.onMouseUp);
  }

  // ミニマップの上のホイールは、エディタのスクロールに回す（行・ページ単位の値は px にする）
  private readonly onWheel = (event: WheelEvent) => {
    event.preventDefault();
    const scroller = this.view.scrollDOM;
    const unit = event.deltaMode === 1 ? this.view.defaultLineHeight : event.deltaMode === 2 ? scroller.clientHeight : 1;
    scroller.scrollBy({ top: event.deltaY * unit, left: event.deltaX * unit });
  };

  private readonly onEnter = () => {
    this.hover = true;
    this.refresh();
  };

  private readonly onLeave = () => {
    this.hover = false;
    this.refresh();
  };

  private readonly onScroll = () => this.refresh();
}

// ボタンの矢印（10×10 の折れ線。文字の「›」は小さく細くて見えにくいので、線で描く）
function chevron(points: string): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("width", "10");
  svg.setAttribute("height", "10");
  svg.setAttribute("viewBox", "0 0 10 10");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", points);
  path.setAttribute("fill", "none");
  path.setAttribute("stroke", "currentColor");
  path.setAttribute("stroke-width", "1.5");
  path.setAttribute("stroke-linecap", "round");
  path.setAttribute("stroke-linejoin", "round");
  svg.append(path);
  return svg;
}

export const minimap = ViewPlugin.fromClass(Minimap);
