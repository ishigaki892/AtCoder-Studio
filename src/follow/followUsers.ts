// 追跡するユーザーの設定（Phase 31。元の版の D-253。docs/windows-features-plan.md 13 章の決めたこと 11）。
// 設定1・設定2の「追跡」の欄（1 行に 1 人）の読み方と、保存してよいかの決め方。tests/followUsers.test.ts で確かめる。
// Rust 側（storage.rs の check_follow_settings）と同じ決め方。保存のときは Rust 側でも確かめる。
// 知らせの文には ID を入れない

// 追跡できる人数
export const MAX_FOLLOW = 30;

// AtCoder の ID の形（Rust 側の atcoder_problems::valid_user と同じ。空は使わない）
const USER = /^[A-Za-z0-9_]{1,16}$/;

// 欄の文字から、ID の並びを作る（前後の空白を除き、空の行は飛ばす）
export function followLines(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== "");
}

// 大文字と小文字だけが違う ID は、前のものだけを残す
export function distinctUsers(users: string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const user of users) {
    const key = user.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      out.push(user);
    }
  }
  return out;
}

// 保存できないわけ（保存できるなら null）
export function followProblem(users: string[]): string | null {
  if (users.some((user) => !USER.test(user))) {
    return "形の違う ID があるので、保存しません。英数字と _ で、16 文字までにしてください（1 行に 1 人）";
  }
  const count = distinctUsers(users).length;
  if (count > MAX_FOLLOW) {
    return `追跡するユーザーは ${MAX_FOLLOW} 人までです（今は ${count} 人）。保存しません`;
  }
  return null;
}

// 欄に出す文字（1 行に 1 人）
export function followText(users: string[]): string {
  return users.join("\n");
}
