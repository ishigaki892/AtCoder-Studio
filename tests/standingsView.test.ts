// サイドバーの「コンテスト」の、順位・予想 perf・予想 diff の出し方（src/sidebar/standingsView.ts）のテスト
// （Phase 21。D-230・D-233。AC21-05・07・10）。動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  RATING_COLORS,
  STALE_MS,
  difficultyOf,
  formatRank,
  nextStandings,
  rankText,
  ratingColor,
  shouldReload,
  type StandingsView,
} from "../src/sidebar/standingsView.ts";
import type { StandingsSummary } from "../src/ipc/submit.ts";

const SUMMARY: StandingsSummary = {
  mine: { rank: 25, ratedRank: 25.5, rated: true },
  performance: 1509,
  tasks: [
    { task: "x_a", difficulty: null },
    { task: "x_b", difficulty: 1491 },
  ],
  note: null,
  fixed: true,
};

test("AC21-05：前に読んでから 1 分たっていなければ、読み直さない", () => {
  const now = 1_000_000;
  assert.equal(STALE_MS, 60_000);
  assert.equal(shouldReload(undefined, now), true);
  assert.equal(shouldReload(now - 59_999, now), false);
  assert.equal(shouldReload(now - 60_000, now), true);
});

test("レートの色は 400 ごと（灰・茶・緑・水・青・黄・橙・赤）", () => {
  assert.equal(RATING_COLORS.length, 8);
  assert.equal(ratingColor(0), RATING_COLORS[0]);
  assert.equal(ratingColor(399), RATING_COLORS[0]);
  assert.equal(ratingColor(400), RATING_COLORS[1]);
  assert.equal(ratingColor(1199), RATING_COLORS[2]);
  assert.equal(ratingColor(1200), RATING_COLORS[3]);
  assert.equal(ratingColor(1999), RATING_COLORS[4]);
  assert.equal(ratingColor(2000), RATING_COLORS[5]);
  assert.equal(ratingColor(2799), RATING_COLORS[6]);
  assert.equal(ratingColor(2800), RATING_COLORS[7]);
  assert.equal(ratingColor(4500), RATING_COLORS[7]);
});

test("順位の出し方：同順位の平均は .5、参加していなければ「参加していません」", () => {
  assert.equal(formatRank(25), "25");
  assert.equal(formatRank(25.5), "25.5");
  assert.equal(rankText({ rank: 25, ratedRank: 25.5, rated: true }), "全体 25 位 ／ Rated 内 25.5 位");
  assert.equal(
    rankText({ rank: 10, ratedRank: 10.5, rated: false }),
    "全体 10 位 ／ Rated 内 10.5 位（Unrated の参加。Rated の人の中に入れたときの順位）",
  );
  assert.equal(rankText(null), "参加していません");
});

test("AC21-10：順位表だけ読めなかったときは、理由を出し、前の結果を残す", () => {
  const read = nextStandings(null, { kind: "read", summary: SUMMARY, readAtMs: 5 });
  assert.deepEqual(read, { summary: SUMMARY, readAtMs: 5, error: null, notStarted: false });
  const failed = nextStandings(read, { kind: "failed", message: "順位表を読めません（HTTP 500）" });
  assert.deepEqual(failed, {
    summary: SUMMARY,
    readAtMs: 5,
    error: "順位表を読めません（HTTP 500）",
    notStarted: false,
  });
  // 前がなくても、理由は出す
  assert.deepEqual(nextStandings(null, { kind: "failed", message: "x" }), {
    summary: null,
    readAtMs: null,
    error: "x",
    notStarted: false,
  });
  // 読めたら、理由は消える
  const again = nextStandings(failed, { kind: "read", summary: SUMMARY, readAtMs: 9 });
  assert.deepEqual(again, { summary: SUMMARY, readAtMs: 9, error: null, notStarted: false });
});

test("始まる前は「読まなかった」とし、届かなかったとき（提出状況だけ）は前のまま", () => {
  const previous: StandingsView = { summary: SUMMARY, readAtMs: 5, error: null, notStarted: false };
  assert.deepEqual(nextStandings(previous, { kind: "notStarted" }), {
    summary: null,
    readAtMs: null,
    error: null,
    notStarted: true,
  });
  assert.equal(nextStandings(previous, null), previous);
  assert.equal(nextStandings(previous, undefined), previous);
  assert.equal(nextStandings(null, null), null);
});

test("AC21-07：問題の予想 diff を引く（なければ null）", () => {
  assert.equal(difficultyOf(SUMMARY, "x_b"), 1491);
  assert.equal(difficultyOf(SUMMARY, "x_a"), null);
  assert.equal(difficultyOf(SUMMARY, "x_z"), null);
  assert.equal(difficultyOf(null, "x_b"), null);
});
