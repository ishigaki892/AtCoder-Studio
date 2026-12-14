// 問題ごとの「自力」「解説」「解き直す」のボタン（D-257・D-258）。問題文の欄と、ローカル版の右の欄（D-280）で使う
import { ONLINE } from "../edition";
import { SOLVED_LABELS, type ProblemMarks, type SolvedBy } from "../ipc/problemMarks";

type Props = {
  // 問題 ID
  task: string;
  marks: ProblemMarks;
  // 自力 AC・解説 AC の記録を変えるとき（null で記録なし）
  onMark: (id: string, solved: SolvedBy | null) => Promise<void>;
  // 解き直しの印を付け外しするとき
  onRetry: (id: string, on: boolean) => Promise<void>;
  onError: (message: string) => void;
};

// 記録の出る場所（ボタンの説明に使う）
function markHint(solved: SolvedBy): string {
  if (ONLINE) {
    return `${SOLVED_LABELS[solved]}で解いたと記録する（過去問の表に出ます）`;
  }
  return `${SOLVED_LABELS[solved]}で解いたと記録する${solved === "editorial" ? "（「記録」の「解説 AC」に出ます）" : ""}`;
}

function MarkButtons({ task, marks, onMark, onRetry, onError }: Props) {
  const mark = marks[task];
  const since = mark?.retry;
  return (
    // 自力 AC・解説 AC の記録（D-257）。押すとその記録、押されているものをもう一度押すと記録なし
    <span className="problem-marks" role="group" aria-label="どう解いたかの記録">
      {(["self", "editorial"] as const).map((solved) => {
        const pressed = mark?.solved === solved;
        return (
          <button
            key={solved}
            type="button"
            className={`problem-mark ${pressed ? `pressed mark-${solved}` : ""}`}
            aria-pressed={pressed}
            title={pressed ? `「${SOLVED_LABELS[solved]}」の記録を外す` : markHint(solved)}
            onClick={() =>
              onMark(task, pressed ? null : solved).catch((e) => onError(`記録を保存できません：${String(e)}`))
            }
          >
            {SOLVED_LABELS[solved]}
          </button>
        );
      })}
      {/* 解き直しの印（D-258）。「自力」「解説」とは別に付け外しする */}
      <button
        type="button"
        className={`problem-mark ${since ? "pressed mark-retry" : ""}`}
        aria-pressed={since !== undefined}
        title={
          since
            ? `解き直しの印を外す（${since} から）`
            : `解き直す問題として印を付ける（「${ONLINE ? "過去問" : "記録"}」の「解き直し」に出ます）`
        }
        onClick={() =>
          onRetry(task, since === undefined).catch((e) => onError(`印を保存できません：${String(e)}`))
        }
      >
        解き直す
      </button>
    </span>
  );
}

export default MarkButtons;
