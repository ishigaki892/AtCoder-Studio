// 「サンプルを保存」の結果の知らせ（D-112。ProblemPane.tsx から、テストのために移した。Phase 25 作業 1）
import type { SavedSamples } from "../ipc/problem";

// 保存の結果を 1 行で説明する。問題のサンプルより大きい番号の sample-N は、「テストケースを足す」で足したものかもしれないので、
// 消さずに、そのままでよいと知らせる（D-243）
export function describeSaved(saved: SavedSamples): string {
  const folder = saved.folder || "（パッケージの直下）";
  const parts = [`${folder} に ${saved.written.length} 件書きました`];
  if (saved.unchanged.length > 0) {
    parts.push(`${saved.unchanged.length} 件は同じ内容なのでそのままです`);
  }
  if (saved.skipped.length > 0) {
    parts.push(`${saved.skipped.join("、")} は内容が違うので上書きしていません`);
  }
  if (saved.leftover.length > 0) {
    parts.push(
      `問題のサンプルより大きい番号の ${saved.leftover.join("、")} があります（自分で足したケースなら、そのままで構いません）`,
    );
  }
  return parts.join("。");
}
