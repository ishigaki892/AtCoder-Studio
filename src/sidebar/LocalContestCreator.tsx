import { useEffect, useRef, useState, type FormEvent } from "react";
import { createLocalContest, type ContestCreated } from "../ipc/scaffold";
import { ContestDone, firstMain } from "./ContestResults";

// 「問題のフォルダを作る」（ローカル版。D-281）。ファイル一覧の上の段に出す。
// コンテスト ID と問題の数から、`abc480/abc480_a` 〜 を作業領域の直下に作る。通信はしない

const DEFAULT_COUNT = "7";

type Phase =
  | { kind: "idle" }
  | { kind: "running" }
  | { kind: "done"; created: ContestCreated }
  | { kind: "error"; message: string };

type Props = {
  hidden: boolean;
  // 作り終えた。first は、作れた最初の問題の main（なければ null）
  onCreated: (first: string | null) => void;
  onClose: () => void;
};

function LocalContestCreator({ hidden, onCreated, onClose }: Props) {
  const [contest, setContest] = useState("");
  const [count, setCount] = useState(DEFAULT_COUNT);
  const [phase, setPhase] = useState<Phase>({ kind: "idle" });
  const running = phase.kind === "running";
  const inputRef = useRef<HTMLInputElement>(null);

  // 開いたら、入力欄に移る
  useEffect(() => {
    if (!hidden) {
      inputRef.current?.focus();
    }
  }, [hidden]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    const id = contest.trim();
    if (!id || running) {
      return;
    }
    // 範囲と ID の形は Rust 側が確かめる。整数でない値だけ、ここで断る
    const problems = Number(count);
    if (count.trim() === "" || !Number.isSafeInteger(problems)) {
      setPhase({ kind: "error", message: "問題の数は 1〜26 の整数で入れてください" });
      return;
    }
    setPhase({ kind: "running" });
    try {
      const created = await createLocalContest(id, problems);
      setPhase({ kind: "done", created });
      onCreated(firstMain(created));
    } catch (e) {
      setPhase({ kind: "error", message: String(e) });
    }
  }

  return (
    <div className="contest-creator" hidden={hidden}>
      <form className="contest-creator-form" noValidate onSubmit={(event) => void submit(event)}>
        <input
          ref={inputRef}
          className="contest-creator-input"
          value={contest}
          placeholder="コンテスト ID（例：abc480）"
          aria-label="作るコンテストの ID"
          spellCheck={false}
          autoCapitalize="off"
          disabled={running}
          onChange={(event) => setContest(event.target.value)}
        />
        <input
          className="contest-creator-input contest-creator-count"
          value={count}
          inputMode="numeric"
          title="問題の数（1〜26）"
          aria-label="問題の数"
          disabled={running}
          onChange={(event) => setCount(event.target.value)}
        />
        <span className="contest-creator-unit">問</span>
        <button type="submit" className="run-button contest-creator-button" aria-disabled={running}>
          {running ? "作っています…" : "作る"}
        </button>
        <button type="button" className="file-tree-action" title="閉じる" aria-label="閉じる" onClick={onClose}>
          ×
        </button>
      </form>
      {phase.kind === "done" && (
        <>
          <ContestDone created={phase.created} />
          <div className="contest-creator-note">
            問題文はないので、サンプルは「テストケースを足す」で貼り付けてください。実行時間・メモリの制限と比べ方は
            test/compare.json、ランダムテストの入力の形式は examples/ の生成器（gen）で直せます
          </div>
        </>
      )}
      {phase.kind === "error" && (
        <div className="contest-creator-status failed" role="alert">
          {phase.message}
        </div>
      )}
    </div>
  );
}

export default LocalContestCreator;
