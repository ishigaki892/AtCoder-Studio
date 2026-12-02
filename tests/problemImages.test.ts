// 問題文の画像の差し替えの決め方（src/panels/problemImages.ts）のテスト（Phase 23。F7 の 7・8）。
// 動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import { FAILED_NOTE, isSafeImageSrc, planFills, SLOT_CLASS, type ImageView } from "../src/panels/problemImages.ts";

const PNG = "data:image/png;base64,iVBORw0KGgo=";
const GIF = "data:image/gif;base64,R0lGODlhAQABAAAAACw=";

test("目印のクラスと、読み込めなかったときの文は Rust 側と同じ", () => {
  // src-tauri/src/sanitize.rs の SLOT_CLASS、images.rs と同じ文（usage.md にも書く）
  assert.equal(SLOT_CLASS, "acd-image-slot");
  assert.equal(FAILED_NOTE, "［画像を読み込めませんでした。公式ページで見てください］");
});

test("src は、IDE が作る data: の URL（PNG・JPEG・GIF・WebP の base64）だけを通す", () => {
  for (const src of [
    PNG,
    GIF,
    "data:image/jpeg;base64,/9j/4AAQ",
    "data:image/webp;base64,UklGRiQAAABXRUJQ",
    "data:image/png;base64,",
  ]) {
    assert.equal(isSafeImageSrc(src), true, src);
  }
  for (const src of [
    null,
    undefined,
    42,
    "",
    "https://img.atcoder.jp/abc999/a.png",
    "http://example.com/a.png",
    "javascript:alert(1)",
    "data:image/svg+xml;base64,PHN2Zz4=",
    "data:text/html;base64,PHNjcmlwdD4=",
    "data:image/png,<svg>",
    "data:image/png;base64,abc\" onerror=\"alert(1)",
    "data:image/png;base64,ab cd",
    "DATA:image/png;base64,AAAA",
    " data:image/png;base64,AAAA",
    "data:image/png;base64,AAAA\n",
    "data:image/png;base64,AA=A",
  ]) {
    assert.equal(isSafeImageSrc(src), false, String(src));
  }
});

test("目印の数と結果の数が合えば、目印ごとに差し替える", () => {
  const results: ImageView[] = [
    { src: PNG, alt: "図 1", width: 300 },
    { src: null, alt: "", width: null },
    { src: GIF, alt: "", width: null },
    { src: "javascript:alert(1)", alt: "x", width: 10 },
  ];
  assert.deepEqual(planFills(4, results), [
    { kind: "image", src: PNG, alt: "図 1", width: 300 },
    { kind: "failed" },
    { kind: "image", src: GIF, alt: "", width: null },
    { kind: "failed" },
  ]);
});

test("目印の数と結果の数が合わなければ、どの目印も「読み込めませんでした」にする", () => {
  const results: ImageView[] = [{ src: PNG, alt: "", width: null }];
  assert.deepEqual(planFills(2, results), [{ kind: "failed" }, { kind: "failed" }]);
  assert.deepEqual(planFills(0, results), []);
  assert.deepEqual(planFills(2, null), [{ kind: "failed" }, { kind: "failed" }]);
  assert.deepEqual(planFills(0, []), []);
});

test("width は 1〜2000 の整数だけ、alt は 200 文字までの文字だけを使う", () => {
  const results: ImageView[] = [
    { src: PNG, alt: "a".repeat(250), width: 0 },
    { src: PNG, alt: "b", width: 2001 },
    { src: PNG, alt: "c", width: 30.5 },
    { src: PNG, alt: "d", width: 2000 },
    { src: PNG, alt: 7 as unknown as string, width: "300" as unknown as number },
  ];
  const fills = planFills(5, results);
  assert.deepEqual(fills[0], { kind: "image", src: PNG, alt: "a".repeat(200), width: null });
  assert.deepEqual(fills[1], { kind: "image", src: PNG, alt: "b", width: null });
  assert.deepEqual(fills[2], { kind: "image", src: PNG, alt: "c", width: null });
  assert.deepEqual(fills[3], { kind: "image", src: PNG, alt: "d", width: 2000 });
  assert.deepEqual(fills[4], { kind: "image", src: PNG, alt: "", width: null });
});
