import { test } from "node:test";
import assert from "node:assert/strict";
import { cellClass, cellText, cellTitle, countText, sourceText } from "../src/past/pastTab.ts";
import type { PastView } from "../src/ipc/atcoderProblems.ts";

// 過去問のタブの開く・閉じる・Ctrl+W・Ctrl+S・state.json は、設定のタブ（Phase 26）と一緒に tests/centerTabs.test.ts で確かめる

// AC24-05・07：ますの文字・色・説明（偽の問題 ID）
test("ますは diff（なければ —）、AC は緑・提出ありは黄、説明に問題 ID・diff・AC 状況", () => {
  const ac = { problem: "abc999_d", difficulty: { value: 581, experimental: false }, status: "ac" as const };
  const tried = { problem: "abc999_g", difficulty: { value: 2400, experimental: true }, status: "tried" as const };
  const none = { problem: "abc999_h", difficulty: null, status: null };
  assert.equal(cellText(ac), "581");
  assert.equal(cellText(tried), "2400?");
  assert.equal(cellText(none), "—");
  assert.equal(cellClass(ac), "past-ac");
  assert.equal(cellClass(tried), "past-tried");
  assert.equal(cellClass(none), "");
  assert.equal(cellTitle(ac, true), "abc999_d\ndiff 581\nAC");
  assert.match(cellTitle(tried, true), /^abc999_g\ndiff 2400\?\n.*試験的な推定.*\n提出あり（AC なし）$/);
  assert.equal(cellTitle(none, true), "abc999_h\ndiff なし\n未提出");
  // ID がなければ、AC 状況は出さない
  assert.equal(cellTitle(none, false), "abc999_h\ndiff なし");
});

test("表の上の数と、使った ID の出どころ（ID は出さない）", () => {
  const view: PastView = {
    category: "abc",
    columns: [],
    rows: [],
    acCount: 3,
    problemCount: 120,
    userSource: "login",
    errors: [],
    truncated: false,
  };
  assert.equal(countText(view), "AC 3 / 120 問");
  assert.equal(sourceText(view), "AC 状況：（ログインしているアカウント）");
  assert.equal(countText({ ...view, userSource: "none", acCount: 0 }), "120 問");
  assert.match(sourceText({ ...view, truncated: true }), /続きは次の「更新」で読みます/);
});
