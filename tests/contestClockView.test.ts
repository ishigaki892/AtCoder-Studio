// ツールバーの残り時間（src/panels/contestClockView.ts）のテスト（Phase 22。AC22-01・02・03・06 の表示の形）。
// 動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  clockContest,
  clockView,
  formatDuration,
  formatPeriod,
  needsRefresh,
  startWatchTarget,
  WARN_SECONDS,
  type Period,
} from "../src/panels/contestClockView.ts";

// 2026-10-26 21:00 日本時間（12:00 UTC）から 100 分
const START = Date.UTC(2026, 9, 26, 12, 0, 0) / 1000;
const period: Period = { contest: "abc999", name: "AtCoder Beginner Contest 999", start: START, end: START + 6000 };

test("時間の形：1 時間未満は分:秒、24 時間未満は時:分:秒、24 時間以上は日と時:分:秒", () => {
  assert.equal(formatDuration(0), "0:00");
  assert.equal(formatDuration(59), "0:59");
  assert.equal(formatDuration(42 * 60 + 15), "42:15");
  assert.equal(formatDuration(3599), "59:59");
  assert.equal(formatDuration(3600), "1:00:00");
  assert.equal(formatDuration(3600 + 23 * 60 + 45), "1:23:45");
  assert.equal(formatDuration(86399), "23:59:59");
  assert.equal(formatDuration(86400), "1 日 0:00:00");
  assert.equal(formatDuration(3 * 86400 + 4 * 3600 + 5 * 60), "3 日 4:05:00");
});

test("開始前は「開始まで」、開催中は「残り」、終わったら出さない（AC22-01・02・03）", () => {
  assert.deepEqual(clockView(period, START - 5025), { text: "開始まで 1:23:45", warn: false });
  assert.deepEqual(clockView(period, START - 1), { text: "開始まで 0:01", warn: false });
  assert.deepEqual(clockView(period, START), { text: "残り 1:40:00", warn: false });
  assert.deepEqual(clockView(period, START + 6000 - 2535), { text: "残り 42:15", warn: false });
  assert.equal(clockView(period, START + 6000), null);
  assert.equal(clockView(period, START + 99999), null);
});

test("残り 5 分を切ったら注意の色（AC22-02）", () => {
  assert.equal(WARN_SECONDS, 300);
  assert.deepEqual(clockView(period, START + 6000 - 300), { text: "残り 5:00", warn: false });
  assert.deepEqual(clockView(period, START + 6000 - 299), { text: "残り 4:59", warn: true });
  assert.deepEqual(clockView(period, START + 6000 - 1), { text: "残り 0:01", warn: true });
  // 開始前は、5 分を切っても注意の色にしない
  assert.deepEqual(clockView(period, START - 10), { text: "開始まで 0:10", warn: false });
});

test("24 時間以上のコンテスト（AC22-06）", () => {
  const long: Period = { ...period, end: START + 10 * 86400 };
  assert.deepEqual(clockView(long, START + 3600), { text: "残り 9 日 23:00:00", warn: false });
});

test("開催期間は日本時間（同じ日なら終わりは時刻だけ）", () => {
  assert.equal(formatPeriod(START, START + 6000), "2026-10-26 21:00〜22:40");
  // 日をまたぐ（日本時間の 0 時をまたぐ）
  assert.equal(formatPeriod(START, START + 4 * 3600), "2026-10-26 21:00〜2026-10-27 01:00");
  assert.equal(formatPeriod(START - 21 * 3600, START - 21 * 3600 + 60), "2026-10-26 00:00〜00:01");
});

test("0 になったら 1 回だけ読み直す。読んだときに終わっていたものは読み直さない", () => {
  // 開催中に読み、終わりの時刻を過ぎた
  assert.equal(needsRefresh(period, START + 10, START + 6000, false), true);
  assert.equal(needsRefresh(period, START + 10, START + 6001, false), true);
  // まだ終わっていない
  assert.equal(needsRefresh(period, START + 10, START + 5999, false), false);
  // もう読み直した
  assert.equal(needsRefresh(period, START + 10, START + 6000, true), false);
  // 読んだときにもう終わっていた
  assert.equal(needsRefresh(period, START + 6000, START + 7000, false), false);
  // 開始前に読んだものも、終わりを過ぎたら読み直す
  assert.equal(needsRefresh(period, START - 100, START + 6000, false), true);
});

test("開始の通知のために Rust に伝えるのは、始まる前のコンテストだけ（AC22-11）", () => {
  assert.equal(startWatchTarget(period, START - 1), "abc999");
  assert.equal(startWatchTarget(period, START - 86400), "abc999");
  // 始まったあと・終わったあとは伝えない（見ていたコンテストが始まったときだけ知らせるため）
  assert.equal(startWatchTarget(period, START), null);
  assert.equal(startWatchTarget(period, START + 99999), null);
  assert.equal(startWatchTarget(null, START - 1), null);
});

test("出すコンテスト：「一覧」を押したコンテストが先。なければ今の問題のコンテスト", () => {
  assert.equal(clockContest("abc999", null), "abc999");
  assert.equal(clockContest("abc999", "abc1000"), "abc1000");
  assert.equal(clockContest(null, "abc1000"), "abc1000");
  assert.equal(clockContest(null, null), null);
  // 空白だけは、ないものとする
  assert.equal(clockContest(null, "  "), null);
  assert.equal(clockContest("abc999", " abc1000 "), "abc1000");
});
