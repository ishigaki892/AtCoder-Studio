import { useState } from "react";
import { addCaseBlocked } from "./addCase";

// 「テスト結果」のタブの上の「テストケースを足す」（Phase 25 作業 1。D-243）。ボタンで開く・たたむ形（決めたこと F3 の 5）。
// 入力と期待出力を貼り付けて「足す」で、実行の対象のテストケースのフォルダに sample-N を足す。足しただけでは実行しない
type Props = {
  // 実行の状態・信頼・実行の対象から決まる、「足す」を押せない理由。押せるなら null
  blocked: string | null;
  // 足す。ok なら 2 つの欄を空にし、失敗したら残す（決めたこと F3 の 4）。message は欄の下に出す
  onAdd: (input: string, expected: string) => Promise<{ ok: boolean; message: string }>;
};

function AddCaseForm({ blocked, onAdd }: Props) {
  const [open, setOpen] = useState(false);
  const [input, setInput] = useState("");
  const [expected, setExpected] = useState("");
  const [adding, setAdding] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const reason = adding ? "足しているところです" : addCaseBlocked(blocked, input, expected);

  async function add() {
    if (reason !== null) {
      return;
    }
    setAdding(true);
    try {
      const result = await onAdd(input, expected);
      setMessage(result.message);
      if (result.ok) {
        setInput("");
        setExpected("");
      }
    } finally {
      setAdding(false);
    }
  }

  return (
    <div className="add-case">
      <div className="test-actions">
        <button
          type="button"
          className="case-action"
          aria-expanded={open}
          title="入力と期待出力を貼り付けて、テストケースのフォルダに sample-N として足します"
          onClick={() => setOpen(!open)}
        >
          テストケースを足す
        </button>
      </div>
      {open && (
        <div className="add-case-form">
          <label className="add-case-field">
            <span className="case-label">入力</span>
            <textarea
              className="add-case-text"
              rows={4}
              spellCheck={false}
              wrap="off"
              value={input}
              onChange={(event) => setInput(event.target.value)}
            />
          </label>
          <label className="add-case-field">
            <span className="case-label">期待出力（空なら、比べずに出力を見るだけのケース〔目視確認〕になります）</span>
            <textarea
              className="add-case-text"
              rows={4}
              spellCheck={false}
              wrap="off"
              value={expected}
              onChange={(event) => setExpected(event.target.value)}
            />
          </label>
          <div className="test-actions">
            <button
              type="button"
              className="case-action"
              aria-disabled={reason !== null}
              title={reason ?? "実行の対象のテストケースのフォルダに足します（上書きはしません）"}
              onClick={() => void add()}
            >
              足す
            </button>
            <button type="button" className="case-action" onClick={() => setOpen(false)}>
              閉じる
            </button>
            {reason && <span className="test-note">{reason}</span>}
          </div>
          {message && <div className="test-notice">{message}</div>}
        </div>
      )}
    </div>
  );
}

export default AddCaseForm;
