// 難易度（diff）の出し方（src/past/difficulty.ts）のテスト（Phase 24。D-241。AC24-01〜03）。動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  EXPERIMENTAL_TIP,
  PREDICTED_TIP,
  PROBLEMS_TIP,
  difficultyLabel,
  taskDifficulty,
} from "../src/past/difficulty.ts";

test("AC24-01：難易度は数字、試験的な推定には「?」が付く", () => {
  assert.equal(difficultyLabel({ value: 581, experimental: false }), "581");
  assert.equal(difficultyLabel({ value: 2400, experimental: true }), "2400?");
});

test("AC24-02：サイドバーは AtCoder Problems の難易度を先に使い、なければ予想 diff", () => {
  assert.deepEqual(taskDifficulty({ value: 581, experimental: false }, 600), {
    label: "581",
    value: 581,
    tip: PROBLEMS_TIP,
  });
  assert.deepEqual(taskDifficulty({ value: 2400, experimental: true }, null), {
    label: "2400?",
    value: 2400,
    tip: EXPERIMENTAL_TIP,
  });
  assert.deepEqual(taskDifficulty(undefined, 1234), { label: "1234", value: 1234, tip: PREDICTED_TIP });
});

test("AC24-03：どちらもなければ出さない", () => {
  assert.equal(taskDifficulty(undefined, null), null);
});
