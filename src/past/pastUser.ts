// 過去問の AC 状況に使う AtCoder の ID（Phase 24。元の版の D-241。docs/windows-features-plan.md 7 章の F8 の 3・14）。
// 画面には ID そのものを出さず、どこの ID を使ったかだけを出す。tests/pastUser.test.ts で確かめる

// 設定の画面で受け付ける形：英数字と _ だけ、16 文字まで（空は「ログインしているアカウントの ID を使う」）。
// Rust 側（atcoder_problems::valid_user）と同じ決め方。保存のときは Rust 側でも確かめる
export function validAtcoderUser(user: string): boolean {
  return user === "" || /^[A-Za-z0-9_]{1,16}$/.test(user);
}

export type UserSource = "settings" | "login" | "none";

// 表の見出しに出す、AC 状況に使った ID の出どころ（ID は出さない）
export function userSourceLabel(source: UserSource): string {
  switch (source) {
    case "settings":
      return "AC 状況：（設定の ID）";
    case "login":
      return "AC 状況：（ログインしているアカウント）";
    case "none":
      return "AC 状況：なし（設定の画面の「過去問」で ID を入れるか、ログインしてください）";
  }
}
