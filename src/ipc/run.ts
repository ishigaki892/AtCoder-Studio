// 通常実行とサンプルテストのコマンドの呼び出し（Rust 側は src-tauri/src/run.rs）
import { Channel, invoke } from "@tauri-apps/api/core";
import type { DebugEvent } from "./debug";
import type { Target } from "./workspace";

export type LogKind = "info" | "build" | "stdout" | "stderr";

export type Diagnostic = {
  level: string;
  message: string;
  rendered: string;
  file: string | null;
  line: number | null;
};

export type RunOutcome =
  | { kind: "exited"; code: number }
  | { kind: "signaled"; signal: number }
  | { kind: "timedOut" }
  | { kind: "outputLimit"; stream: LogKind }
  | { kind: "stopped" };

export type Finish =
  | { kind: "failed"; message: string }
  | { kind: "compileError" }
  | { kind: "buildStopped" }
  | {
      kind: "tested";
      total: number;
      accepted: number;
      failed: number;
      unjudged: number;
      interrupted: boolean;
      // 実行したケースのうち最も長い実行時間（止めたケースは含めない）。実行履歴に出す（Phase 4a 作業 4）
      maxElapsedMs: number | null;
      // 続けて行った検査で問題が見つかったケースの数（kp。D-295）
      checkFailed: number;
    }
  | {
      kind: "interactiveTested";
      total: number;
      accepted: number;
      // WA・RE・TLE・MLE・OLE など、AC でないもの
      failed: number;
      interrupted: boolean;
      // 実行したケースのうち最も長い実行時間（止めたケースは含めない）
      maxElapsedMs: number | null;
    }
  | {
      kind: "randomTested";
      // 予定の回数（compare.json の randomCount）
      total: number;
      // 解答を判定した回数（失敗した回を含む。止めた回は含めない）
      done: number;
      // 1 回目の seed。i 回目（0 から）の seed は開始の seed + i
      startSeed: number;
      // 解答が AC でなかった最初の回。なければ null
      failure: RandomFailure | null;
      interrupted: boolean;
      // 解答の実行時間のうち最長（止めた回は含めない）
      maxElapsedMs: number | null;
    }
  // デバッグをした（Phase 5。D-146）。exitCode はプログラムの終了コード（届かなかったら null）、stopped は停止の操作で止めた
  | { kind: "debugged"; exitCode: number | null; stopped: boolean }
  // AtCoder に提出した（Phase 6。D-148 §2.8。実行履歴だけに出る）。verdict・score は判定が決まったら入る、
  // error は送れなかった・受け付けられなかったときの理由
  | {
      kind: "submitted";
      contest: string;
      task: string;
      submissionId: number | null;
      verdict: string | null;
      score: string | null;
      error: string | null;
    }
  | { kind: "ran"; outcome: RunOutcome; elapsedMs: number; outputLeftOpen: boolean }
  // 計算量を測った（Phase 45。D-270。実行履歴には残さない）
  | ({ kind: "measured" } & Measured)
  // 行ごとの実行回数を測った（kp。Phase 53。D-290。実行履歴には残さない）
  | ({ kind: "profiled" } & Profiled)
  // watch の変数の移り変わりを記録した（kp。Phase 53。D-291。実行履歴には残さない）
  | ({ kind: "traced" } & Traced);

// 1 行の実行回数。line は main.kp の行（1 始まり）
export type LineCount = { line: number; count: number };

// 時間のかかった、遅い書き方の行（kpc 0.1.13 から。D-305）。what は書き方、why は何に時間がかかるか、fix は直し方。
// calls は呼んだ回数、items は触った要素の数の合計
export type SlowLine = { line: number; what: string; why: string; fix: string; calls: number; items: number };

export type Profiled = {
  // 文のある行だけ。一度も通らなかった行は 0
  lines: LineCount[];
  // 重い順
  slow: SlowLine[];
  // 最後まで動いたか（false なら、時間切れで打ち切ったところまでの回数）
  finished: boolean;
  // 入力の説明（「test/input.txt」「sample-1」など）
  input: string;
  exitCode: number;
};

export type Traced = {
  // kpc の書いた記録（1 行 1 つの JSON。panels/traceData.ts で読む）
  text: string;
  input: string;
  // 最後まで動かなかったときの理由。記録は、そこまでのもの
  problem: string | null;
};

// 実行回数・移り変わりをどの入力で測るか：input.txt・テストケース・生成器
export type ProfileInput = { kind: "file" } | { kind: "case"; name: string } | { kind: "generator" };

// 計算量の 1 段（Phase 45。D-270）。scale は大きさの割合（1/128〜1）、時間はミリ秒、メモリは KiB
export type ComplexityStep = {
  scale: number;
  inputBytes: number;
  timesMs: number[];
  medianMs: number;
  memoryKib: number | null;
  // 1 回の時間の上限を超えた
  timedOut: boolean;
};

export type Measured = {
  steps: ComplexityStep[];
  // 伸び方の指数（当てはめられなければ null）と、近い形の名前
  exponent: number | null;
  shape: string | null;
  // 割合 1 の時間。estimated なら伸び方からの見積もり
  fullMs: number | null;
  estimated: boolean;
  memoryKib: number | null;
  // compare.json の時間の制限・メモリの制限と、1 回の時間の上限
  timeLimitMs: number;
  memoryLimitMib: number;
  stepLimitMs: number;
  interrupted: boolean;
  note: string | null;
};

// ランダムテストで見つかった失敗（Phase 4b 作業 3。D-143）
export type RandomFailure = {
  seed: number;
  // 判定の略語（WA・RE・TLE・MLE・OLE など）
  verdict: string;
  // テストのフォルダに保存したケースの名前（`random-N`）。保存できなかったら null
  case: string | null;
  // 同じ入力がすでに保存されていた（case はその名前）
  alreadySaved: boolean;
  // より小さい反例を探した結果（D-296）。大きさは語の数。前の版の履歴では null。seed は保存した反例のもの
  shrunk: { seed: number; firstWords: number; words: number; tried: number } | null;
};

// サンプルテストのケースの判定
export type Verdict =
  | { kind: "accepted" }
  | { kind: "wrongAnswer" }
  | { kind: "unjudged" }
  | { kind: "runtimeError"; outcome: RunOutcome }
  | { kind: "timedOut" }
  | { kind: "memoryLimit" }
  | { kind: "outputLimit" }
  | { kind: "outputIncomplete" }
  | { kind: "interrupted" }
  | { kind: "notRun" };

export type CaseResult = {
  name: string;
  verdict: Verdict;
  elapsedMs: number | null;
  input: string;
  // 入力が大きいので、input は先頭だけ（E-14）
  inputTruncated: boolean;
  expected: string | null;
  actual: string;
  stderr: string;
  // 期待出力のファイル（`sample-N.out`）の、パッケージのフォルダからの相対パス
  outFile: string;
  // 実際の出力を期待出力として保存できない理由。保存できるなら null（Phase 4a 作業 3。D-137）
  saveBlocked: string | null;
  // 最大使用メモリ（KiB。ローカルの計測。D-141）。受け取れなかったら null
  memoryKib: number | null;
  // 対話テストの、やり取りなど（Phase 4c。D-144）。サンプルテスト・ランダムテストでは null
  interaction: Interaction | null;
  // kp の検査付きの実行の結果か（Phase 54。D-294）
  checked: boolean;
  // 検査が止めた理由（main.kp の位置）。検査に止められたときだけ
  runtimeError: RuntimeError | null;
  // サンプルテストに続けて行った検査の結果（kp。D-295）。検査していなければ null。判定・出力・時間は、検査なしのもの
  inspection: Inspection | null;
};

export type RuntimeError = { code: string; line: number; column: number; message: string };

export type Inspection =
  | { kind: "passed" }
  // error は、検査が場所と理由を知らせたとき。なければ、reason に終わり方
  | { kind: "failed"; error: RuntimeError | null; reason: string }
  // 最後まで動かせなかったので、分からない
  | { kind: "unclear"; reason: string };

export type Interaction = {
  // 時系列で並べたやり取り。同じ側が続けて出力したものは 1 つ
  turns: { from: "solution" | "judge"; text: string }[];
  // やり取りが長いので、省略した
  turnsOmitted: boolean;
  // ジャッジの標準エラー（解答の標準エラーは CaseResult.stderr）
  judgeStderr: string;
  // 判定の補足（ジャッジの終わり方、時間切れの注意など）
  note: string | null;
};

export type RunEvent =
  | { type: "log"; kind: LogKind; text: string }
  | { type: "diagnostics"; items: Diagnostic[] }
  | { type: "caseStarted"; name: string }
  | { type: "case"; result: CaseResult }
  // サンプルテストに続けて検査している（kp。D-295）。name は今のケース（準備の間は null）
  | { type: "inspecting"; name: string | null }
  // ランダムテストの index 回目（1 から）を始めた。seed は生成器に渡す値（D-143）
  | { type: "randomProgress"; index: number; total: number; seed: number }
  // より小さい反例を探している（D-296）
  | { type: "randomShrinking"; seed: number; firstWords: number; words: number }
  // デバッグの知らせ（Phase 5。D-146）
  | { type: "debug"; event: DebugEvent }
  // 計算量の 1 段の結果（Phase 45。D-270）
  | { type: "complexityStep"; step: ComplexityStep }
  | { type: "finished"; finish: Finish };

// ビルドして実行する（test が true ならサンプルテスト）。終わるまで返らない。
// 経過は onEvent で受け取る（09 K-07：チャンネル）。
// cases は、サンプルテストで実行するケースの名前（`sample-N`）。渡さなければ全部（Phase 4a 作業 2。D-137）。
// checked は、サンプルテストを kpc の実行時の検査付きにするか（kp だけ。Phase 54。D-294）
export function startRun(
  target: Target,
  test: boolean,
  onEvent: (event: RunEvent) => void,
  cases?: string[],
  checked = false,
): Promise<void> {
  const channel = new Channel<RunEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("start_run", { target, test, cases: cases ?? null, checked, onEvent: channel });
}

// 対話テストを始める（Phase 4c 作業 2。D-144）。終わるまで返らない。経過は onEvent で受け取る。
// cases は、実行するケースの名前（`interactive-N`）。渡さなければ全部
export function startInteractive(
  target: Target,
  onEvent: (event: RunEvent) => void,
  cases?: string[],
): Promise<void> {
  const channel = new Channel<RunEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("start_interactive", { target, cases: cases ?? null, onEvent: channel });
}

// ランダムテストを始める（Phase 4b 作業 3。D-143）。終わるまで返らない。経過は onEvent で受け取る
export function startRandom(target: Target, onEvent: (event: RunEvent) => void): Promise<void> {
  const channel = new Channel<RunEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("start_random", { target, onEvent: channel });
}

// 計算量を測る（Phase 45。D-270）。終わるまで返らない。経過は onEvent で受け取る
export function startComplexity(target: Target, onEvent: (event: RunEvent) => void): Promise<void> {
  const channel = new Channel<RunEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("start_complexity", { target, onEvent: channel });
}

// 行ごとの実行回数（kp。D-290）か、watch の変数の移り変わり（trace が true。D-291）を記録する（Phase 53）。終わるまで返らない。経過は onEvent で受け取る
export function startRecording(
  target: Target,
  trace: boolean,
  input: ProfileInput,
  onEvent: (event: RunEvent) => void,
): Promise<void> {
  const channel = new Channel<RunEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("start_recording", { target, trace, input, onEvent: channel });
}

// 実行中の処理を止める
export function stopRun(): Promise<void> {
  return invoke<void>("stop_run");
}
