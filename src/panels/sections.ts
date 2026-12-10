// 問題文の区画（Phase 32。D-256・F17 の 2・3）。Rust 側（src-tauri/src/problem.rs の sections）と同じ決め方：
// 問題文の中の h3 ごとに、その h3 だけを含む、いちばん近い祖先の要素を区画とする。問題文の根（問題文の欄の要素）そのものまでは上がらず、
// 見つからない h3 は使わない。祖先の h3 の数は上へ行くほど減らないので、いちばん近い祖先（親）が h3 を 1 つだけ含むときだけ、親が区画になる。
// 古い ABC（ABC001〜041 など）の 3 通りの作り（div.part > h3＋section・div.part > section > h3・section > h3）と、
// 今の作り（div.part > section > h3）を同じに扱う。問題文は Rust 側で無害化してあり、id・class は残っていないので、h3 と祖先の関係だけで決める。
// DOM の要素の小さな形（SectionElement）だけに頼るので、テストでは偽の要素で確かめる（tests/sections.test.ts）

// 入力例・出力例の見出しに足す「コピー」のボタンのクラス（ProblemPane.tsx。D-177）
export const COPY_BUTTON_CLASS = "sample-copy";

// 見出しが「入力例 N」「出力例 N」の区画（Rust 側がサンプルを読む区画と同じ。problem.rs）
export const SAMPLE_HEADING = /^(入力例|出力例)\s*\d+$/;

export interface SectionChild {
  readonly nodeType: number;
  readonly textContent: string | null;
  readonly classList?: { contains(token: string): boolean };
}

export interface SectionElement {
  readonly parentElement: SectionElement | null;
  readonly childNodes: ArrayLike<SectionChild>;
  querySelectorAll(selectors: string): ArrayLike<SectionElement>;
  querySelector(selectors: string): SectionElement | null;
}

export interface Section<E> {
  // h3 の文字（空白をまとめたもの。「コピー」のボタンの文字は入れない）
  heading: string;
  // 見出しの h3
  title: E;
  // 区画の要素
  element: E;
}

const ELEMENT_NODE = 1;

// h3 の見出しの文字。「コピー」のボタン（h3 の中に足す）の文字は入れない（F17 の足す条件 a）
export function headingText(title: SectionElement): string {
  const parts: string[] = [];
  for (const child of Array.from(title.childNodes)) {
    if (child.nodeType === ELEMENT_NODE && child.classList?.contains(COPY_BUTTON_CLASS)) {
      continue;
    }
    parts.push(child.textContent ?? "");
  }
  return parts.join("").split(/\s+/).filter((part) => part !== "").join(" ");
}

// 問題文の区画（文書の順）
export function findSections<E extends SectionElement>(root: E): Section<E>[] {
  const found: Section<E>[] = [];
  for (const title of Array.from(root.querySelectorAll("h3"))) {
    const parent = title.parentElement;
    if (parent === null || parent === root || parent.querySelectorAll("h3").length !== 1) {
      continue;
    }
    found.push({ heading: headingText(title), title: title as E, element: parent as E });
  }
  return found;
}

// 「コピー」のボタンを足す所：見出しが入力例・出力例の区画の、見出しと、区画の最初の pre。もうボタンがある見出しは入れない
export function copyTargets<E extends SectionElement>(root: E): { title: E; pre: E }[] {
  const targets: { title: E; pre: E }[] = [];
  for (const { heading, title, element } of findSections(root)) {
    const pre = element.querySelector("pre");
    if (pre === null || title.querySelector(`.${COPY_BUTTON_CLASS}`) !== null || !SAMPLE_HEADING.test(heading)) {
      continue;
    }
    targets.push({ title, pre: pre as E });
  }
  return targets;
}
