// ローカル版の中央の「記録」のタブ（D-280）。通常版の「過去問」のタブのうち、手で付けた記録の一覧
// （「解き直し」「解説 AC」。RetryList.tsx）だけを出す
import { useState } from "react";
import type { ProblemId } from "../ipc/problem";
import type { ProblemMarks } from "../ipc/problemMarks";
import RetryList, { type MarkListMode } from "./RetryList";

type Props = {
  current: ProblemId | null;
  onSelect: (id: ProblemId) => void;
  marks: ProblemMarks;
  onRetry: (id: string, on: boolean) => Promise<void>;
};

const MODES: { id: MarkListMode; label: string }[] = [
  { id: "retry", label: "解き直し" },
  { id: "editorial", label: "解説 AC" },
];
// アプリを開いている間だけ覚える（タブを閉じても残す）
let lastMode: MarkListMode = "retry";

function RecordsView({ current, onSelect, marks, onRetry }: Props) {
  const [mode, setMode] = useState<MarkListMode>(lastMode);
  const tabs = (
    <div className="past-categories" role="tablist" aria-label="記録の種類">
      {MODES.map(({ id, label }) => (
        <button
          key={id}
          type="button"
          role="tab"
          aria-selected={mode === id}
          className={`past-category ${mode === id ? "selected" : ""}`}
          onClick={() => {
            lastMode = id;
            setMode(id);
          }}
        >
          {label}
        </button>
      ))}
    </div>
  );
  return (
    <RetryList
      key={mode}
      mode={mode}
      tabs={tabs}
      user=""
      loggedIn={false}
      current={current}
      onSelect={onSelect}
      marks={marks}
      onRetry={onRetry}
    />
  );
}

export default RecordsView;
