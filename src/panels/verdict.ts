// 判定の略語（AC・WA など）から、色のクラスを選ぶ（Phase 48。D-284）。
// クラスは App.css で --verdict-color を決め、印（.verdict-badge）の背景や、サイドバーの「コンテスト」の文字の色に使う
const OWN_COLOR = new Set(["AC", "WA", "TLE", "MLE", "RE", "CE"]);

// 判定中（WJ・WR と、「3/15」「3/15 WA」のような途中の表示）は、決まるまで灰色にする。
// OLE・IE など、自分の色を持たないものは「そのほか」
export function verdictClass(label: string): string {
  if (OWN_COLOR.has(label)) {
    return `verdict-${label.toLowerCase()}`;
  }
  return label === "WJ" || label === "WR" || label.includes("/") ? "verdict-wj" : "verdict-other";
}
