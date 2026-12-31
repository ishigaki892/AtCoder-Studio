// エディタの上に出す、実行回数の説明（kp。Phase 53。D-290）：入力・いちばん多い行・打ち切り・色の見方・「消す」
import type { Profiled } from "../ipc/run";
import { countText, hottest } from "../editor/heat";

function HeatBanner({ profiled, onClear }: { profiled: Profiled; onClear: () => void }) {
  const top = hottest(profiled.lines);
  const notes = [
    `実行回数（${profiled.input}）`,
    top ? `最多：${top.line} 行目の ${countText(top.count)}` : "文のある行がありません",
  ];
  if (profiled.slow.length > 0) {
    const lines = [...new Set(profiled.slow.map((item) => item.line))];
    notes.push(`遅い書き方：${lines.join("・")} 行目`);
  }
  if (!profiled.finished) {
    notes.push("時間切れで打ち切ったので、そこまでの回数です");
  } else if (profiled.exitCode !== 0) {
    notes.push(`終了コード ${profiled.exitCode} で終わりました`);
  }
  const text = notes.join("・");
  return (
    <div className="heat-banner">
      <span className="heat-banner-text" title={`${text}\n回数には、組み込みの中の手間（sort・sum・配列のコピーなど）は入りません`}>
        {text}
      </span>
      <span className="heat-legend" title="最多の行との比の対数で 5 段に分けています">
        少
        {[0, 1, 2, 3, 4].map((level) => (
          <span key={level} className={`heat-swatch heat-swatch-${level}`} />
        ))}
        多
      </span>
      <button type="button" className="case-action" title="色と回数を消します（編集しても消えます）" onClick={onClear}>
        消す
      </button>
    </div>
  );
}

export default HeatBanner;
