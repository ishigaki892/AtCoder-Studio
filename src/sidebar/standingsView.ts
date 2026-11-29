// サイドバーの「コンテスト」の、順位・予想 perf・予想 diff の出し方（Phase 21。D-230・D-233）。
// 画面の部品（ContestView.tsx）から使う小さな関数。tests/standingsView.test.ts で確かめる
import type { MyResult, StandingsOutcome, StandingsSummary } from "../ipc/submit";

// 開き直したときに読み直すまでの間（D-218。順位表も同じ）
export const STALE_MS = 60_000;

// 前に読もうとした時刻（ミリ秒。なければ undefined）から、今読み直すか
export function shouldReload(triedAt: number | undefined, now: number): boolean {
  return triedAt === undefined || now - triedAt >= STALE_MS;
}

// レートの色（400 ごと。暗い背景で読めるように明るくした色。決めたこと 14。CP3 で見て変えられる）
export const RATING_COLORS = [
  "#C0C0C0", // 灰：〜399
  "#D4A373", // 茶：400〜799
  "#4CD964", // 緑：800〜1199
  "#3FD7E0", // 水：1200〜1599
  "#5B9BFF", // 青：1600〜1999
  "#E6D84A", // 黄：2000〜2399
  "#FFA94D", // 橙：2400〜2799
  "#FF6B6B", // 赤：2800〜
] as const;

export function ratingColor(value: number): string {
  const index = Math.min(RATING_COLORS.length - 1, Math.max(0, Math.floor(value / 400)));
  return RATING_COLORS[index];
}

// Rated 内の順位（同順位の平均で .5 が付く）
export function formatRank(rank: number): string {
  return Number.isInteger(rank) ? String(rank) : rank.toFixed(1);
}

// 順位の 1 行。参加していなければ「参加していません」
export function rankText(mine: MyResult | null): string {
  if (!mine) {
    return "参加していません";
  }
  const text = `全体 ${mine.rank} 位 ／ Rated 内 ${formatRank(mine.ratedRank)} 位`;
  return mine.rated ? text : `${text}（Unrated の参加。Rated の人の中に入れたときの順位）`;
}

// 画面に出している順位表の結果
export type StandingsView = {
  summary: StandingsSummary | null;
  // 順位表を読んだ時刻（ミリ秒）
  readAtMs: number | null;
  // 最後に読もうとしたときの、順位表だけの失敗の理由
  error: string | null;
  // コンテストが始まる前なので読まなかった
  notStarted: boolean;
};

// 新しく届いた順位表の結果（届かなければ null）から、出すものを決める。
// 順位表だけ読めなかったときは、理由を出し、前の順位などを残す（D-233。AC21-10）
export function nextStandings(
  previous: StandingsView | null,
  outcome: StandingsOutcome | null | undefined,
): StandingsView | null {
  if (!outcome) {
    return previous;
  }
  switch (outcome.kind) {
    case "read":
      return { summary: outcome.summary, readAtMs: outcome.readAtMs, error: null, notStarted: false };
    case "notStarted":
      return { summary: null, readAtMs: null, error: null, notStarted: true };
    case "failed":
      return {
        summary: previous?.summary ?? null,
        readAtMs: previous?.readAtMs ?? null,
        error: outcome.message,
        notStarted: false,
      };
  }
}

// 問題の予想 diff（出せなければ null）
export function difficultyOf(summary: StandingsSummary | null, task: string): number | null {
  return summary?.tasks.find((entry) => entry.task === task)?.difficulty ?? null;
}
