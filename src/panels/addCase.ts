// 「テストケースを足す」の小さな純粋な関数（Phase 25 作業 1。D-243）

// 1 つの欄の大きさの上限（改行を直す前の UTF-8 のバイト数。Rust 側の problem::CASE_TEXT_LIMIT と同じ）
export const CASE_TEXT_LIMIT = 4 * 1024 * 1024;

// 足したケース（Rust 側の commands::AddedCaseView）
export type AddedCase = {
  // パッケージのディレクトリからのテストケースのフォルダ
  folder: string;
  // 足したケースの名前（sample-N）
  name: string;
  // 期待出力（.out）を作ったか
  hasExpected: boolean;
};

// UTF-8 のバイト数
function utf8Length(text: string): number {
  return new TextEncoder().encode(text).length;
}

// 「足す」を押せない理由。押せるなら null。base は、実行の状態・信頼・実行の対象から決まる理由（それを先に出す）。
// 入力は空にできない。期待出力は空でよい（目視確認のケース）。大きさは Rust 側でも同じ数で確かめる
export function addCaseBlocked(base: string | null, input: string, expected: string): string | null {
  if (base !== null) {
    return base;
  }
  if (input === "") {
    return "入力を貼り付けてください";
  }
  for (const [label, text] of [
    ["入力", input],
    ["期待出力", expected],
  ] as const) {
    if (utf8Length(text) > CASE_TEXT_LIMIT) {
      return `${label}が 4 MiB（4,194,304 バイト）を超えています`;
    }
  }
  return null;
}

// 足したあとの知らせ（足しただけでは実行しない）
export function describeAdded(added: AddedCase): string {
  const folder = added.folder || "（パッケージの直下）";
  const files = added.hasExpected ? "（.in と .out）" : "（.in だけ。目視確認のケース）";
  return `${folder} に ${added.name} を足しました${files}。続けて「サンプルテスト」を押してください`;
}
