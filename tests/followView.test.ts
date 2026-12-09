// 右下の「追跡」の表の出し方（src/follow/followView.ts）のテスト（Phase 31。D-253・D-254。計画書 13 章）。
// ID は偽のものだけを使う。動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  canRefresh,
  cellView,
  elapsedText,
  followAfterRead,
  followFromStandings,
  followGuide,
  groupRankText,
  officialRankText,
  REFRESH_COOLDOWN_MS,
  rowNote,
  scoreText,
  tabOnShowSubmissions,
  totalTimeText,
  userLabel,
  type FollowState,
} from "../src/follow/followView.ts";
import type { FollowCell, FollowRow, FollowTable, StandingsSummary } from "../src/ipc/submit.ts";

const EMPTY: FollowCell = { state: "empty", score: 0, elapsedSecs: null, penalty: 0, count: 0 };

function row(overrides: Partial<FollowRow> = {}): FollowRow {
  return {
    user: "fake_user",
    me: false,
    found: true,
    submitted: true,
    rank: 12,
    groupRank: 1,
    rating: 1500,
    score: 300,
    penalty: 1,
    elapsedSecs: 1234,
    cells: [EMPTY],
    ...overrides,
  };
}

function table(overrides: Partial<FollowTable> = {}): FollowTable {
  return {
    tasks: [{ task: "fake_a", label: "A" }],
    rows: [row({ me: true, user: "fake_me" })],
    meKnown: true,
    followCount: 2,
    ...overrides,
  };
}

const SUMMARY: StandingsSummary = { mine: null, performance: null, tasks: [], note: null, fixed: true };

test("AC31-02：ますの出し方。AC は経過時間（m:ss）と誤答（+n）、誤答だけは −n、判定待ちは「…」、出していなければ空", () => {
  assert.deepEqual(cellView({ state: "accepted", score: 100, elapsedSecs: 754, penalty: 2, count: 3 }), {
    kind: "accepted",
    text: "12:34",
    sub: "(+2)",
  });
  assert.deepEqual(cellView({ state: "accepted", score: 100, elapsedSecs: 65, penalty: 0, count: 1 }), {
    kind: "accepted",
    text: "1:05",
    sub: null,
  });
  assert.deepEqual(cellView({ state: "tried", score: 0, elapsedSecs: null, penalty: 3, count: 3 }), {
    kind: "tried",
    text: "−3",
    sub: null,
  });
  // 誤答に数えない提出（コンパイルエラーなど）だけのときは、提出の回数
  assert.equal(cellView({ state: "tried", score: 0, elapsedSecs: null, penalty: 0, count: 1 }).text, "−1");
  assert.equal(cellView({ state: "pending", score: 0, elapsedSecs: null, penalty: 0, count: 1 }).text, "…");
  assert.deepEqual(cellView(EMPTY), { kind: "empty", text: "", sub: null });
});

test("時間と得点：60 分を超えても分で数える（m:ss）。得点は整数ならそのまま", () => {
  assert.equal(elapsedText(0), "0:00");
  assert.equal(elapsedText(59), "0:59");
  assert.equal(elapsedText(6000), "100:00");
  assert.equal(elapsedText(null), "");
  assert.equal(scoreText(300), "300");
  assert.equal(scoreText(0), "0");
  assert.equal(scoreText(12.5), "12.5");
});

test("AC31-10（D-254）：「#」は提出のある行だけ。公式の順位も提出のある行だけ。ほかは「—」", () => {
  assert.equal(groupRankText(row({ groupRank: 2 })), "2");
  assert.equal(groupRankText(row({ submitted: false, rank: null, groupRank: null })), "—");
  assert.equal(officialRankText(row({ rank: 123 })), "123");
  assert.equal(officialRankText(row({ submitted: false, rank: null, groupRank: null })), "—");
  assert.equal(totalTimeText(row({ elapsedSecs: 3725 })), "62:05");
  assert.equal(totalTimeText(row({ elapsedSecs: null })), "—");
});

test("決めたこと 3：自分の行は ID に「（自分）」を添える。AC31-04：順位表にいない・提出がない", () => {
  assert.equal(userLabel(row({ me: true, user: "fake_me" })), "fake_me（自分）");
  assert.equal(userLabel(row({ user: "fake_other" })), "fake_other");
  assert.equal(rowNote(row()), null);
  assert.equal(rowNote(row({ found: false, submitted: false, rank: null, groupRank: null })), "この順位表にいません");
  assert.equal(rowNote(row({ submitted: false, rank: null, groupRank: null })), "提出なし");
});

test("AC31-08：追跡するユーザーが 0 人なら設定の案内。いれば出さない", () => {
  const guide = followGuide(table({ followCount: 0 }));
  assert.ok(guide !== null);
  assert.match(guide, /設定/);
  assert.match(guide, /追跡/);
  assert.equal(followGuide(table()), null);
});

test("「更新」の結果：読めたら表、始まる前なら表を出さない、ログインしていない・失敗なら前の表を残す（AC31-05・06）", () => {
  const read = followAfterRead(null, { kind: "read", table: table(), readAtMs: 1000 });
  assert.deepEqual(read, { table: table(), readAtMs: 1000, error: null, notStarted: false, notLoggedIn: false });
  assert.deepEqual(followAfterRead(read, { kind: "notStarted" }), {
    table: null,
    readAtMs: null,
    error: null,
    notStarted: true,
    notLoggedIn: false,
  });
  assert.deepEqual(followAfterRead(read, { kind: "notLoggedIn" }), { ...read, notLoggedIn: true });
  assert.deepEqual(followAfterRead(read, { kind: "failed", message: "読めません" }), { ...read, error: "読めません" });
  assert.deepEqual(followAfterRead(null, { kind: "failed", message: "読めません" }), {
    table: null,
    readAtMs: null,
    error: "読めません",
    notStarted: false,
    notLoggedIn: false,
  });
});

test("AC31-03：サイドバーの読みの順位表からも表を新しくする（時刻も）。届かなければ前のまま", () => {
  const before: FollowState = { table: table(), readAtMs: 1000, error: "前の失敗", notStarted: false, notLoggedIn: true };
  const next = table({ followCount: 3 });
  assert.deepEqual(followFromStandings(before, { kind: "read", summary: SUMMARY, follow: next, readAtMs: 2000 }), {
    table: next,
    readAtMs: 2000,
    error: null,
    notStarted: false,
    notLoggedIn: false,
  });
  assert.equal(followFromStandings(before, null), before);
  assert.equal(followFromStandings(before, undefined), before);
  assert.equal(followFromStandings(null, null), null);
  assert.deepEqual(followFromStandings(before, { kind: "notStarted" }), {
    table: null,
    readAtMs: null,
    error: null,
    notStarted: true,
    notLoggedIn: false,
  });
  // 「自分の提出」は読めた（ログインしている）ので、ログインの案内は消す
  assert.deepEqual(followFromStandings(before, { kind: "failed", message: "順位表を読めません" }), {
    ...before,
    error: "順位表を読めません",
    notLoggedIn: false,
  });
});

test("決めたこと 10：「更新」は押してから 10 秒は押せない", () => {
  assert.equal(REFRESH_COOLDOWN_MS, 10_000);
  assert.equal(canRefresh(null, 5), true);
  assert.equal(canRefresh(1_000, 1_000 + 9_999), false);
  assert.equal(canRefresh(1_000, 1_000 + 10_000), true);
});

test("AC31-07：「提出結果」を出すときは、「追跡」を出していても「提出結果」のタブにする", () => {
  assert.equal(tabOnShowSubmissions("follow"), "submissions");
  assert.equal(tabOnShowSubmissions("submissions"), "submissions");
});
