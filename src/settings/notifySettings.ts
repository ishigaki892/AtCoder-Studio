// 設定の画面の「通知」のタブ（Phase 22。元の版の D-239。docs/windows-features-plan.md 5 章の決めたこと 8）。
// タブの並び・テストの通知を出すかの決め方・説明の文を、tests/notifySettings.test.ts で確かめるために、ここに置く
import type { NotifySettings } from "../ipc/state";

// 設定の画面のタブ（id と名前）。「通知」は「提出」の次（元の版の並び）。「過去問」は「通知」の次（Phase 24。元の版での並びは未確認）
export const SETTINGS_SECTIONS = [
  ["keys", "キー"],
  ["colors", "色"],
  ["view", "表示"],
  ["problem", "問題文"],
  ["submit", "提出"],
  ["notify", "通知"],
  // 過去問（Phase 24）：AC 状況に使う AtCoder の ID
  ["past", "過去問"],
  // 追跡（Phase 31。元の版の D-253）：追跡するユーザーの ID。元の版での並びは未確認
  ["follow", "追跡"],
  ["python", "Python"],
  ["snippets", "スニペット"],
  ["templates", "テンプレート"],
] as const;

export type Section = (typeof SETTINGS_SECTIONS)[number][0];

// 保存したときにテストの通知を出すか（どちらかをオフからオンにしたとき。Rust 側の notify::turned_on と同じ決め方）
export function willTestNotify(before: NotifySettings, after: NotifySettings): boolean {
  return (!before.judge && after.judge) || (!before.contestStart && after.contestStart);
}

const COMMON_NOTE =
  "どちらも、IDE の窓が手前にないときだけ知らせます。オフからオンにして保存すると、テストの通知を 1 回出します（settings.json を手で書き換えたときは出しません）。";

// macOS：元の版の usage.md の「通知」の節と同じ考え
const MAC_NOTE =
  "初めてのときは、macOS が通知を許可するかを聞くので「許可」を押してください。出ないときは、システム設定の「通知」で AtCoder Studio を許可してください（IDE からは、許可されているかが分かりません）。集中モードの間は、バナーが出ません。";

// Windows（Phase 22）：通知領域のアイコンの吹き出し（src-tauri/src/notify.rs の balloon）。許可の確認は出ない見込み（推測）。
// 出方は docs/windows-features-plan.md 5 章の CP3c で確かめる
const WINDOWS_NOTE =
  "知らせるときは、タスクバーの右の通知領域に AtCoder Studio のアイコンを出し（隠れているアイコンの中に入ることがあります）、10 秒ほどで消します。出ないときは、Windows の設定の「システム」→「通知」で、このアプリの通知がオンになっているかを確かめてください（IDE からは、オンかどうかが分かりません）。応答不可（集中モード）の間は、バナーが出ません。";

// 「通知」のタブの説明。windows は Windows で動いているか（画面からは panels/logLinks.ts の IS_WINDOWS を渡す）
export function notifyNote(windows: boolean): string {
  return `${COMMON_NOTE}${windows ? WINDOWS_NOTE : MAC_NOTE}`;
}
