// AtCoder Problems（kenkoooo.com。非公式のサービス）のデータ（Phase 24。D-241・D-242。Rust 側は src-tauri/src/atcoder_problems.rs）
import { invoke } from "@tauri-apps/api/core";

// 難易度。value は 400 未満を直した整数。experimental は試験的な推定（「?」を付ける）
export type Difficulty = { value: number; experimental: boolean };

export type DifficultiesView = {
  // 難易度のある問題だけ（問題 ID → 難易度）
  values: Record<string, Difficulty>;
  // 読めなかった理由（保存してあるものを使ったときも入る）
  error: string | null;
};

// 問題の難易度。AtCoder Problems のデータを、保存から 24 時間は読み直さずに使う。AtCoder の ID は送らない
export function problemDifficulties(problems: string[]): Promise<DifficultiesView> {
  return invoke<DifficultiesView>("problem_difficulties", { problems });
}
