// 難易度（diff）の出し方（Phase 24。D-241。問題文の欄の見出し・サイドバーの「コンテスト」・過去問の表で使う）
import type { Difficulty } from "../ipc/atcoderProblems";

// 「581」、試験的な推定なら「2400?」
export function difficultyLabel(difficulty: Difficulty): string {
  return `${difficulty.value}${difficulty.experimental ? "?" : ""}`;
}

export const PROBLEMS_TIP = "AtCoder Problems の難易度（50% の確率で解けるレート）";
export const EXPERIMENTAL_TIP = "AtCoder Problems の難易度（元にした結果が少ない、試験的な推定）";
export const PREDICTED_TIP = "予想 diff（近似）";

// サイドバーの「コンテスト」の 1 行の diff（元の版の usage.md のとおり）：
// AtCoder Problems に難易度があればそれ、なければ順位表からの予想 diff（予想を出せるコンテストのときだけ）
export type TaskDifficulty = { label: string; value: number; tip: string };

export function taskDifficulty(
  problems: Difficulty | undefined,
  predicted: number | null,
): TaskDifficulty | null {
  if (problems) {
    return {
      label: difficultyLabel(problems),
      value: problems.value,
      tip: problems.experimental ? EXPERIMENTAL_TIP : PROBLEMS_TIP,
    };
  }
  if (predicted !== null) {
    return { label: String(predicted), value: predicted, tip: PREDICTED_TIP };
  }
  return null;
}
