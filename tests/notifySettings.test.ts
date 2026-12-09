// 設定の画面の「通知」のタブ（src/settings/notifySettings.ts）のテスト（Phase 22）。
// 動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import { notifyNote, SETTINGS_SECTIONS, willTestNotify } from "../src/settings/notifySettings.ts";

test("タブの並び：「通知」は「提出」の次で、全部で 11 個（「過去問」は「通知」の次、「追跡」は「過去問」の次）", () => {
  assert.deepEqual(
    SETTINGS_SECTIONS.map(([id]) => id),
    ["keys", "colors", "view", "problem", "submit", "notify", "past", "follow", "python", "snippets", "templates"],
  );
  const notify = SETTINGS_SECTIONS.find(([id]) => id === "notify");
  assert.equal(notify?.[1], "通知");
});

test("テストの通知は、どちらかをオフからオンにして保存したときだけ（Rust の turned_on と同じ）", () => {
  const s = (judge: boolean, contestStart: boolean) => ({ judge, contestStart });
  assert.equal(willTestNotify(s(false, false), s(true, false)), true);
  assert.equal(willTestNotify(s(false, false), s(false, true)), true);
  assert.equal(willTestNotify(s(false, false), s(true, true)), true);
  assert.equal(willTestNotify(s(true, false), s(true, true)), true);
  assert.equal(willTestNotify(s(true, false), s(false, true)), true);
  assert.equal(willTestNotify(s(false, false), s(false, false)), false);
  assert.equal(willTestNotify(s(true, true), s(true, true)), false);
  assert.equal(willTestNotify(s(true, true), s(false, false)), false);
  assert.equal(willTestNotify(s(false, true), s(false, true)), false);
});

test("説明：Windows は通知領域のアイコン・Windows の設定の「通知」・応答不可を書き、macOS の言葉は出さない", () => {
  const note = notifyNote(true);
  for (const part of ["IDE の窓が手前にないときだけ", "テストの通知", "通知領域", "10 秒", "Windows の設定", "応答不可"]) {
    assert.ok(note.includes(part), `「${part}」がない：${note}`);
  }
  for (const part of ["macOS", "システム設定", "Mac"]) {
    assert.ok(!note.includes(part), `「${part}」がある：${note}`);
  }
});

test("説明：macOS は元の版の usage.md と同じ考え（システム設定の「通知」・集中モード）", () => {
  const note = notifyNote(false);
  for (const part of ["IDE の窓が手前にないときだけ", "テストの通知", "システム設定", "集中モード"]) {
    assert.ok(note.includes(part), `「${part}」がない：${note}`);
  }
  assert.ok(!note.includes("Windows"), note);
});
