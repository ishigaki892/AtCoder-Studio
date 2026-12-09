// 追跡するユーザーの設定（src/follow/followUsers.ts）のテスト（Phase 31。D-253。計画書 13 章の決めたこと 11。AC31-01）。
// ID は偽のものだけを使う。動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import { distinctUsers, followLines, followProblem, followText, MAX_FOLLOW } from "../src/follow/followUsers.ts";

test("欄の文字：1 行に 1 人。前後の空白を除き、空の行は飛ばす（Windows の改行も）", () => {
  assert.deepEqual(followLines(""), []);
  assert.deepEqual(followLines("fake_a\nfake_b\r\n\n  fake_c  \n"), ["fake_a", "fake_b", "fake_c"]);
  assert.deepEqual(followLines("\n \n"), []);
  assert.equal(followText(["fake_a", "fake_b"]), "fake_a\nfake_b");
  assert.equal(followText([]), "");
});

test("大文字と小文字だけが違う ID は、前のものだけを残す（Rust の distinct_users と同じ）", () => {
  assert.deepEqual(distinctUsers(["fake_A", "fake_b", "FAKE_a", "fake_B", "fake_c"]), ["fake_A", "fake_b", "fake_c"]);
  assert.deepEqual(distinctUsers([]), []);
});

test("AC31-01：形の正しい 3 人は保存できる。形の違う ID が 1 つでもあれば保存しない（文に ID を入れない）", () => {
  assert.equal(followProblem([]), null);
  assert.equal(followProblem(["fake_a", "fake_b", "Fake_9"]), null);
  for (const bad of ["fake-a", "fake a", "fake_user_too_long_x", 'fake"a', "ｆａｋｅ"]) {
    const problem = followProblem(["fake_a", bad, "fake_b"]);
    assert.ok(problem !== null, bad);
    assert.ok(!problem.includes(bad), problem);
    assert.ok(!problem.includes("fake_a"), problem);
    assert.match(problem, /英数字と _ で、16 文字まで/);
  }
});

test("30 人まで。大文字と小文字だけが違うものは 1 人と数える", () => {
  assert.equal(MAX_FOLLOW, 30);
  const users = Array.from({ length: 30 }, (_, i) => `fake_${i}`);
  assert.equal(followProblem(users), null);
  assert.equal(followProblem([...users, "FAKE_0"]), null);
  const over = followProblem([...users, "fake_30"]);
  assert.ok(over !== null);
  assert.match(over, /30 人まで/);
  assert.match(over, /31 人/);
});
