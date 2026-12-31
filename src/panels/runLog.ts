// 実行ログの中身と、終わり方の説明（Phase 2 作業 4）
import type { Finish, LogKind } from "../ipc/run";
import { countText, hottest, slowText } from "../editor/heat";

// lsp は rust-analyzer の状態・失敗の理由・標準エラー（画面で足す行。Phase 3b-2 作業 3。D-130）
export type LogEntryKind = LogKind | "lsp";

export type LogEntry = { kind: LogEntryKind; text: string };

// 続けて届いた同じ種類の出力は 1 つにまとめる（画面の要素を増やしすぎないように）
export function appendLog(log: LogEntry[], kind: LogEntryKind, text: string): LogEntry[] {
  const last = log[log.length - 1];
  if (last && last.kind === kind) {
    return [...log.slice(0, -1), { kind, text: last.text + text }];
  }
  return [...log, { kind, text }];
}

const SIGNAL_NAMES: Record<number, string> = {
  4: "SIGILL",
  6: "SIGABRT",
  8: "SIGFPE",
  9: "SIGKILL",
  10: "SIGBUS",
  11: "SIGSEGV",
};

// 反例の大きさの変化（D-296）。語の数が同じまま、文字数だけが減ることもある
export function wordsChange({ firstWords, words }: { firstWords: number; words: number }): string {
  return words === firstWords ? `語の数 ${words}` : `語の数 ${firstWords} → ${words}`;
}

// 終わり方を 1 行で説明する（AC2-06・AC2-07・AC2-08・AC2-14）
export function describeFinish(finish: Finish, testTitle = "サンプルテスト"): string {
  switch (finish.kind) {
    case "failed":
      return `実行できませんでした：${finish.message}`;
    case "compileError":
      return "CE：コンパイルエラー（実行していません）";
    case "buildStopped":
      return "ビルドを止めました";
    case "tested": {
      // 判定は検査なしのもの。検査で見つかった問題は、後ろに添える（kp。D-295）
      const found = finish.checkFailed > 0 ? `。検査で問題あり ${finish.checkFailed} 件` : "";
      // AC 以外は WA・RE・TLE・MLE・OLE など（D-140）
      const counts = `全 ${finish.total} 件中、AC ${finish.accepted} 件、AC 以外 ${finish.failed} 件、目視確認 ${finish.unjudged} 件`;
      if (finish.interrupted) {
        return `${testTitle}を中断しました（${counts}）${found}`;
      }
      if (finish.failed > 0) {
        return `${testTitle}：失敗（${counts}）${found}`;
      }
      if (finish.unjudged > 0) {
        return `${testTitle}：不正解はありません。目視確認が必要なケースがあります（${counts}）${found}`;
      }
      return `${testTitle}：成功（${counts}）${found}`;
    }
    case "interactiveTested": {
      const counts = `全 ${finish.total} 件中、AC ${finish.accepted} 件、AC 以外 ${finish.failed} 件`;
      if (finish.interrupted) {
        return `対話テストを中断しました（${counts}）`;
      }
      return finish.failed > 0 ? `対話テスト：失敗（${counts}）` : `対話テスト：成功（${counts}）`;
    }
    case "randomTested": {
      // 例：「ランダムテスト：2 回目（seed 101）で WA。random-1 に保存しました」
      if (finish.interrupted) {
        return `ランダムテストを中断しました（${finish.done} / ${finish.total} 回を判定済み）`;
      }
      const failure = finish.failure;
      if (failure) {
        const saved = failure.case
          ? failure.alreadySaved
            ? `同じ入力が ${failure.case} に保存されています`
            : `${failure.case} に保存しました`
          : "保存できませんでした（実行ログを見てください）";
        const found = `ランダムテスト：${finish.done} 回目（seed ${failure.seed}）で ${failure.verdict}。`;
        // より小さい反例を探した結果（D-296）。前の版の履歴にはない
        const shrunk = failure.shrunk;
        if (!shrunk) {
          return `${found}${saved}`;
        }
        return shrunk.seed === failure.seed
          ? `${found}より小さい反例は見つかりませんでした。${saved}`
          : `${found}より小さい反例（seed ${shrunk.seed}、${wordsChange(shrunk)}）を見つけました。${saved}`;
      }
      return `ランダムテスト：成功（${finish.total} 回すべて、愚直解と一致しました）`;
    }
    case "measured": {
      // 計算量（Phase 45。D-270）
      if (finish.interrupted) {
        return `計算量を測るのを止めました（${finish.steps.length} 段を測りました）`;
      }
      const growth =
        finish.exponent === null ? "伸び方は出せませんでした" : `指数 ${finish.exponent.toFixed(2)}（${finish.shape}）`;
      const full =
        finish.fullMs === null
          ? ""
          : `。最大の大きさで${finish.estimated ? "約 " : " "}${finish.fullMs} ms（時間の制限 ${finish.timeLimitMs} ms）`;
      return `計算量：${growth}${full}`;
    }
    case "profiled": {
      // 行ごとの実行回数（kp。Phase 53。D-290）
      const top = hottest(finish.lines);
      const most = top ? `最多は ${top.line} 行目の ${countText(top.count)}` : "文のある行がありません";
      // 遅い書き方の行（kpc 0.1.13 から。D-305）。「main.kp:8」は押すと移動できる
      const slow = finish.slow.map((item) => `\nmain.kp:${item.line}: 遅い書き方：${slowText(item)}\n  直し方：${item.fix}`);
      return `実行回数（${finish.input}）：${most}${finish.finished ? "" : "。時間切れで打ち切ったので、そこまでの回数です"}${slow.join("")}`;
    }
    case "traced":
      // watch の変数の移り変わり（kp。Phase 53。D-291）
      return finish.problem === null
        ? `変数の移り変わりを記録しました（${finish.input}）`
        : `変数の移り変わりを、途中まで記録しました（${finish.input}。${finish.problem}）`;
    case "submitted":
      // AtCoder への提出（Phase 6。D-148 §2.8）
      if (finish.error) {
        return `${finish.task}：${finish.error}`;
      }
      if (finish.verdict) {
        return `${finish.task}：${finish.verdict}${finish.score === null ? "" : `（${finish.score} 点）`}`;
      }
      return finish.submissionId === null
        ? `${finish.task}：送りました（提出の ID は分かりません）`
        : `${finish.task}：送りました（判定は記録されていません）`;
    case "debugged":
      // デバッグ（Phase 5。D-146）
      if (finish.stopped) {
        return "デバッグを止めました";
      }
      return finish.exitCode === null
        ? "デバッグが終わりました（終了コードは届きませんでした）"
        : `デバッグが終わりました（終了コード ${finish.exitCode}）`;
    case "ran": {
      const time = `実行時間 ${finish.elapsedMs} ms（ローカルの計測）`;
      const outcome = finish.outcome;
      switch (outcome.kind) {
        case "exited":
          if (outcome.code === 0) {
            return `正常に終了しました（${time}）`;
          }
          if (outcome.code === 101) {
            return `終了コード 101 で終了しました。Rust の panic で終わったときの値です（${time}）`;
          }
          return `終了コード ${outcome.code} で終了しました（${time}）`;
        case "signaled": {
          const name = SIGNAL_NAMES[outcome.signal];
          return `シグナル ${outcome.signal}${name ? `（${name}）` : ""} で終了しました（${time}）`;
        }
        case "timedOut":
          return "タイムアウトで止めました";
        case "outputLimit":
          return "出力が上限を超えたので止めました";
        case "stopped":
          return "止めました";
      }
    }
  }
}
