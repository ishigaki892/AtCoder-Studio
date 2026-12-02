import { test } from "node:test";
import assert from "node:assert/strict";
import {
  backToFiles,
  cellClass,
  cellText,
  cellTitle,
  closeTarget,
  countText,
  openPastTab,
  PAST_TAB_CLOSED,
  restorePastTab,
  saveIgnored,
  sourceText,
} from "../src/past/pastTab.ts";
import type { PastView } from "../src/ipc/atcoderProblems.ts";

// AC24-11：過去問のタブとファイルのタブの行き来・閉じる
test("過去問のタブ：開くと手前、ファイルを選ぶと後ろ（開いたまま）", () => {
  const opened = openPastTab();
  assert.deepEqual(opened, { open: true, active: true });
  assert.deepEqual(backToFiles(opened), { open: true, active: false });
  // 後ろのときは変えない（同じものを返す）
  const behind = { open: true, active: false };
  assert.equal(backToFiles(behind), behind);
  assert.equal(backToFiles(PAST_TAB_CLOSED), PAST_TAB_CLOSED);
});

test("Ctrl+W は手前のタブを閉じ、Ctrl+S は過去問のタブが手前のとき何もしない", () => {
  assert.equal(closeTarget(openPastTab(), "src/main.rs"), "past");
  assert.equal(closeTarget({ open: true, active: false }, "src/main.rs"), "src/main.rs");
  assert.equal(closeTarget(PAST_TAB_CLOSED, null), null);
  assert.equal(saveIgnored(openPastTab()), true);
  assert.equal(saveIgnored({ open: true, active: false }), false);
  assert.equal(saveIgnored(PAST_TAB_CLOSED), false);
});

test("state.json から戻す（前の版の state.json には項目がない）", () => {
  assert.deepEqual(restorePastTab(true, true), { open: true, active: true });
  assert.deepEqual(restorePastTab(true, false), { open: true, active: false });
  assert.deepEqual(restorePastTab(false, true), PAST_TAB_CLOSED);
  assert.deepEqual(restorePastTab(undefined, undefined), PAST_TAB_CLOSED);
});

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
