// 問題文の画像の差し替えの決め方（Phase 23。D-240・計画書 6 章の F7 の 7・8）。
// Rust 側（src-tauri/src/sanitize.rs）が、img.atcoder.jp の画像を「読み込んでいます」の目印（span.acd-image-slot）にし、
// load_problem_images が目印ごとの結果を返す。画面は、目印の数と結果の数が合うときだけ差し替える。
// img は DOM の API で作り、HTML の文字は差し込まない（ProblemPane.tsx の fillImages）

// 目印のクラス（sanitize.rs の SLOT_CLASS と同じ）
export const SLOT_CLASS = "acd-image-slot";
// 読み込めなかった画像の所に出す文（usage.md と同じ）
export const FAILED_NOTE = "［画像を読み込めませんでした。公式ページで見てください］";

// load_problem_images の結果（目印ごと。src がなければ読み込めなかった）
export type ImageView = { src: string | null; alt: string; width: number | null };

export type Fill =
  | { kind: "image"; src: string; alt: string; width: number | null }
  | { kind: "failed" };

const MAX_ALT = 200;
const MAX_WIDTH = 2000;
// IDE が作る data: の URL の形（PNG・JPEG・GIF・WebP の base64 だけ）
const DATA_URL = /^data:image\/(?:png|jpeg|gif|webp);base64,[A-Za-z0-9+/]*={0,2}$/;

export function isSafeImageSrc(src: unknown): src is string {
  return typeof src === "string" && DATA_URL.test(src);
}

function cleanWidth(width: unknown): number | null {
  return typeof width === "number" && Number.isInteger(width) && width >= 1 && width <= MAX_WIDTH ? width : null;
}

function cleanAlt(alt: unknown): string {
  return typeof alt === "string" ? Array.from(alt).slice(0, MAX_ALT).join("") : "";
}

// 目印 slotCount 個に、何を出すか。結果がない・数が合わないときは、どれも「読み込めませんでした」
export function planFills(slotCount: number, results: ImageView[] | null): Fill[] {
  if (!results || results.length !== slotCount) {
    return Array.from({ length: slotCount }, () => ({ kind: "failed" }) as const);
  }
  return results.map((result): Fill =>
    isSafeImageSrc(result?.src)
      ? { kind: "image", src: result.src, alt: cleanAlt(result.alt), width: cleanWidth(result.width) }
      : { kind: "failed" },
  );
}
