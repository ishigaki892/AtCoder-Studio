// 中央の「過去問」のタブ（Phase 24。元の版の D-236・D-242。docs/windows-features-plan.md 7 章）の、表のますの出し方。
// tests/pastTab.test.ts で確かめるために、ここに置く。
// タブの開く・閉じる・手前かは、Phase 26 で設定のタブと一緒に editor/centerTabs.ts へ移した
import type { PastCell, PastView } from "../ipc/atcoderProblems";
// node のテスト（tests/pastTab.test.ts）からも読めるように、拡張子を付ける（tsconfig の allowImportingTsExtensions）
import { difficultyLabel, EXPERIMENTAL_TIP } from "./difficulty.ts";
import { userSourceLabel } from "./pastUser.ts";

// 表の種類（Phase 24 は ABC・ARC・AGC。AWC・JOI などは、元の版と同じく後のフェーズで足す）
export const PAST_CATEGORIES = [
  { value: "abc", label: "ABC" },
  { value: "arc", label: "ARC" },
  { value: "agc", label: "AGC" },
] as const;

// ますの文字：diff（試験的な推定は「?」）。なければ「—」
export function cellText(cell: PastCell): string {
  return cell.difficulty ? difficultyLabel(cell.difficulty) : "—";
}

// ますの背景：AC は緑、提出したが AC していないものは黄（AC 状況を出していなければ、色なし）
export function cellClass(cell: PastCell): string {
  return cell.status === "ac" ? "past-ac" : cell.status === "tried" ? "past-tried" : "";
}

// ますの説明（マウスを乗せたとき）：問題 ID・diff・AC 状況。showStatus は AC 状況を出しているか（ID があるか）
export function cellTitle(cell: PastCell, showStatus: boolean): string {
  const lines = [cell.problem];
  lines.push(cell.difficulty ? `diff ${difficultyLabel(cell.difficulty)}` : "diff なし");
  if (cell.difficulty?.experimental) {
    lines.push(EXPERIMENTAL_TIP);
  }
  if (showStatus) {
    lines.push(cell.status === "ac" ? "AC" : cell.status === "tried" ? "提出あり（AC なし）" : "未提出");
  }
  return lines.join("\n");
}

// 表の上の数：ID があれば「AC 3 / 120 問」、なければ「120 問」
export function countText(view: PastView): string {
  return view.userSource === "none"
    ? `${view.problemCount} 問`
    : `AC ${view.acCount} / ${view.problemCount} 問`;
}

// 表の上の、AC 状況に使った ID の出どころ（ID は出さない）と、読み切れなかったときの知らせ
export function sourceText(view: PastView): string {
  const truncated = view.truncated ? "（提出が多いので、続きは次の「更新」で読みます）" : "";
  return `${userSourceLabel(view.userSource)}${truncated}`;
}
