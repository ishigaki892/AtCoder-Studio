// 右下パネル（原典 §4.8、D-043）：「提出結果」（Phase 6 作業 3。D-148）と「追跡」（Phase 31。元の版の D-253）のタブ。
// デバッグ情報は、サイドバーの「実行とデバッグ」に置く（Phase 12 作業 1。D-182）。
// 選んでいるタブは覚えない（起動したときは「提出結果」。計画書 13 章の決めたこと 5）。
// どちらの中身も消さずに隠すだけ（「追跡」の「更新」の待ち時間などを残す）
import type { ReactNode } from "react";
import type { BottomTab } from "../follow/followView";

type Props = {
  // 判定を待っている提出がある（「提出結果」のタブに印を出す）
  judging: boolean;
  tab: BottomTab;
  onTab: (tab: BottomTab) => void;
  submissions: ReactNode;
  follow: ReactNode;
};

const TABS: { id: BottomTab; label: string }[] = [
  { id: "submissions", label: "提出結果" },
  { id: "follow", label: "追跡" },
];

function BottomRightPanel({ judging, tab, onTab, submissions, follow }: Props) {
  return (
    <div className="right-panel">
      <div className="panel-tabs" role="tablist">
        {TABS.map(({ id, label }) => (
          <button
            key={id}
            type="button"
            role="tab"
            className={`panel-tab ${tab === id ? "active" : ""}`}
            aria-selected={tab === id}
            onClick={() => onTab(id)}
          >
            {label}
            {id === "submissions" && judging ? "（判定中）" : ""}
          </button>
        ))}
      </div>
      <div className="right-panel-body" role="tabpanel" hidden={tab !== "submissions"}>
        {submissions}
      </div>
      <div className="right-panel-body" role="tabpanel" hidden={tab !== "follow"}>
        {follow}
      </div>
    </div>
  );
}

export default BottomRightPanel;
