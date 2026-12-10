// 問題文の区画の見分け方（src/panels/sections.ts）と、「問題文」「制約」の色付け（src/panels/highlight.ts の markSections）のテスト
// （Phase 32。D-256・F17 の 2・3 と足す条件 a〜c）。動かし方は logLinks.test.ts と同じ（node --test）。
// DOM を作る道具は入れていない（F17 の 3）ので、要素の小さな形をまねた偽の要素で確かめる。
// 形は Rust のテスト（src-tauri/src/problem.rs の OLD_HEADING_OUTSIDE・OLD_NESTED・OLD_NO_PART と、今の div.io-style の形）と同じで、
// 無害化のあと（id・class なし。span は外れる）の形にした。中身は偽のもの（AtCoder の文は写していない）
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  COPY_BUTTON_CLASS,
  copyTargets,
  findSections,
  headingText,
  type SectionElement,
} from "../src/panels/sections.ts";
import { markSections, SECTION_CLASS } from "../src/panels/highlight.ts";

class FakeText {
  readonly nodeType = 3;
  readonly text: string;
  constructor(text: string) {
    this.text = text;
  }
  get textContent(): string {
    return this.text;
  }
}

class FakeElement implements SectionElement {
  readonly nodeType = 1;
  readonly tag: string;
  readonly classes = new Set<string>();
  parentElement: FakeElement | null = null;
  readonly children: (FakeElement | FakeText)[] = [];
  readonly classList = {
    contains: (token: string) => this.classes.has(token),
    toggle: (token: string, force?: boolean) => {
      const on = force ?? !this.classes.has(token);
      if (on) {
        this.classes.add(token);
      } else {
        this.classes.delete(token);
      }
      return on;
    },
  };

  constructor(tag: string, children: (FakeElement | string)[]) {
    this.tag = tag;
    for (const child of children) {
      this.appendChild(typeof child === "string" ? new FakeText(child) : child);
    }
  }

  appendChild(child: FakeElement | FakeText) {
    if (child instanceof FakeElement) {
      child.parentElement = this;
    }
    this.children.push(child);
  }

  get childNodes(): (FakeElement | FakeText)[] {
    return this.children;
  }

  get textContent(): string {
    return this.children.map((child) => child.textContent).join("");
  }

  // 子孫（文書の順）。自分は入れない
  descendants(): FakeElement[] {
    const found: FakeElement[] = [];
    for (const child of this.children) {
      if (child instanceof FakeElement) {
        found.push(child, ...child.descendants());
      }
    }
    return found;
  }

  // テストで使う形だけ：要素の名前（h3・pre など）と、.クラス
  matches(selector: string): boolean {
    return selector.startsWith(".") ? this.classes.has(selector.slice(1)) : this.tag === selector;
  }

  querySelectorAll(selector: string): FakeElement[] {
    return this.descendants().filter((element) => element.matches(selector));
  }

  querySelector(selector: string): FakeElement | null {
    return this.querySelectorAll(selector)[0] ?? null;
  }
}

const el = (tag: string, ...children: (FakeElement | string)[]) => new FakeElement(tag, children);

// 問題文の欄（.problem-statement）。中は無害化したあとの問題文
const container = (...children: FakeElement[]) => el("div", ...children);

// 1 つ目：div.part の直下に h3 があり、中身は隣の section（abc001_1 の形）
function headingOutside() {
  const part = (title: string, ...body: FakeElement[]) => el("div", el("h3", title), el("section", ...body));
  return container(
    part("問題文", el("p", "偽の文その一 ", el("var", "N"))),
    part("制約", el("ul", el("li", el("var", "1 \\leq N \\leq 100")))),
    part("入力", el("p", "入力は以下の形式で与えられる。"), el("pre", el("var", "N"), "\n")),
    part("出力", el("p", "答えを出力せよ。")),
    el("hr"),
    part("入力例 1", el("pre", "1\n")),
    part("出力例 1", el("pre", "2\n"), el("p", "説明の中の例："), el("pre", "not a sample")),
    part("入力例 2", el("pre", "3")),
    part("出力例 2", el("pre", "4")),
    part("入力例 3", el("pre", "5")),
    part("出力例 3", el("pre", "6")),
  );
}

// 2 つ目：#task-statement が入れ子（内側は id のない div になる）で、見出しは div.part > section > h3（abc020_a の形）
function nested() {
  const part = (title: string, ...body: FakeElement[]) => el("div", el("section", el("h3", title), ...body));
  return container(
    el(
      "div",
      part("問題文", el("p", "偽の文その二 ", el("var", "N"))),
      part("制約", el("ul", el("li", el("var", "1 \\leq N \\leq 100")))),
      part("入力", el("p", "入力は以下の形式で与えられる。"), el("pre", el("var", "N"), "\n")),
      part("入力例 1", el("pre", "7")),
      part("出力例 1", el("pre", "8")),
      part("入力例 2", el("pre", "9")),
      part("出力例 2", el("pre", "10")),
    ),
  );
}

// 3 つ目：div.part がなく、section > h3（abc041_a の形）
function noPart() {
  const section = (title: string, ...body: FakeElement[]) => el("section", el("h3", title), ...body);
  return container(
    section("問題文", el("p", "偽の文その三 ", el("var", "N"))),
    section("制約", el("ul", el("li", el("var", "1 \\leq N \\leq 100")))),
    section("入力", el("p", "入力は以下の形式で与えられる。"), el("pre", el("var", "N"), "\n")),
    section("入力例 1", el("pre", "11")),
    section("出力例 1", el("pre", "12")),
    section("入力例 2", el("pre", "13")),
    section("出力例 2", el("pre", "14")),
    section("入力例 3", el("pre", "15")),
    section("出力例 3", el("pre", "16")),
  );
}

// 今の形：div.io-style の中に「入力」と「出力」の 2 つの div.part（F17 の足す条件 b）
function current() {
  const part = (title: string, ...body: FakeElement[]) => el("div", el("section", el("h3", title), ...body));
  return container(
    part("問題文", el("p", "偽の文")),
    part("制約", el("ul", el("li", el("var", "1 \\leq N \\leq 100")))),
    el("div", part("入力", el("pre", el("var", "N"))), part("出力", el("p", "答え"))),
    el("hr"),
    part("入力例 1", el("pre", "1")),
    part("出力例 1", el("pre", "2")),
  );
}

const headings = (root: FakeElement) => findSections(root).map((section) => section.heading);
const tags = (root: FakeElement) => findSections(root).map((section) => section.element.tag);
const preTexts = (root: FakeElement) => copyTargets(root).map((target) => target.pre.textContent);
const marked = (root: FakeElement) =>
  findSections(root)
    .filter((section) => section.element.classes.has(SECTION_CLASS))
    .map((section) => section.heading);

test("見出しが section の外の形：区画は h3 と section を包む div（AC32-01）", () => {
  const root = headingOutside();
  assert.deepEqual(headings(root), [
    "問題文",
    "制約",
    "入力",
    "出力",
    "入力例 1",
    "出力例 1",
    "入力例 2",
    "出力例 2",
    "入力例 3",
    "出力例 3",
  ]);
  assert.ok(tags(root).every((tag) => tag === "div"));
  // 「コピー」は入力例・出力例の見出しに付き、中身は区画の最初の pre（説明の中の pre ではない）
  assert.deepEqual(preTexts(root), ["1\n", "2\n", "3", "4", "5", "6"]);
  assert.ok(copyTargets(root).every((target) => target.title.tag === "h3"));
  markSections(root);
  assert.deepEqual(marked(root), ["問題文", "制約"]);
});

test("#task-statement の入れ子の形：区画は section、サンプルは 2 つ（AC32-02）", () => {
  const root = nested();
  assert.deepEqual(headings(root), ["問題文", "制約", "入力", "入力例 1", "出力例 1", "入力例 2", "出力例 2"]);
  assert.ok(tags(root).every((tag) => tag === "section"));
  assert.deepEqual(preTexts(root), ["7", "8", "9", "10"]);
  markSections(root);
  assert.deepEqual(marked(root), ["問題文", "制約"]);
});

test("div.part がない形：区画は section で、「制約」も色付けする（AC32-03）", () => {
  const root = noPart();
  assert.ok(tags(root).every((tag) => tag === "section"));
  assert.deepEqual(preTexts(root), ["11", "12", "13", "14", "15", "16"]);
  markSections(root);
  assert.deepEqual(marked(root), ["問題文", "制約"]);
});

test("今の形：io-style の中の「入力」「出力」は、それぞれの section が区画（AC32-06・足す条件 b）", () => {
  const root = current();
  const sections = findSections(root);
  assert.deepEqual(
    sections.map((section) => [section.heading, section.element.tag]),
    [
      ["問題文", "section"],
      ["制約", "section"],
      ["入力", "section"],
      ["出力", "section"],
      ["入力例 1", "section"],
      ["出力例 1", "section"],
    ],
  );
  assert.deepEqual(preTexts(root), ["1", "2"]);
  markSections(root);
  assert.deepEqual(marked(root), ["問題文", "制約"]);
});

test("根の直下の h3 と、h3 が 2 つ入った要素の h3 は、区画にしない（F17 の 2）", () => {
  assert.deepEqual(headings(container(el("h3", "問題文"), el("p", "偽の文"))), []);
  const root = container(
    el("div", el("h3", "入力例 1"), el("h3", "出力例 1"), el("pre", "1")),
    el("div", el("div", el("h3", "入力例 2"), el("pre", "2")), el("h3", "出力例 2")),
  );
  assert.deepEqual(headings(root), ["入力例 2"]);
  assert.deepEqual(preTexts(root), ["2"]);
});

// addCopyButtons（ProblemPane.tsx）と同じく、copyTargets の見出しに「コピー」のボタンを足す
function addFakeButtons(root: FakeElement) {
  for (const { title } of copyTargets(root)) {
    const button = el("button", "コピー");
    button.classList.toggle(COPY_BUTTON_CLASS, true);
    title.appendChild(button);
  }
}

test("「コピー」のボタンを足したあとも、見出しの文字・色付け・ボタンの数は変わらない（足す条件 a）", () => {
  for (const make of [headingOutside, nested, noPart, current]) {
    const root = make();
    const before = headings(root);
    const count = copyTargets(root).length;
    addFakeButtons(root);
    assert.deepEqual(headings(root), before);
    // 2 回目（開発のときの React は描画の後の処理を 2 回呼ぶ）は、もうボタンがあるので足さない
    assert.deepEqual(copyTargets(root), []);
    assert.equal(root.querySelectorAll(`.${COPY_BUTTON_CLASS}`).length, count);
    markSections(root);
    assert.deepEqual(marked(root), ["問題文", "制約"]);
  }
});

test("見出しの文字は、空白をまとめ、「コピー」のボタンの文字を入れない", () => {
  const title = el("h3", "  入力例\n 1 ");
  const button = el("button", "コピーしました");
  button.classList.toggle(COPY_BUTTON_CLASS, true);
  title.appendChild(button);
  assert.equal(headingText(title), "入力例 1");
  assert.equal(headingText(el("h3", el("var", "N"), " の値")), "N の値");
});
