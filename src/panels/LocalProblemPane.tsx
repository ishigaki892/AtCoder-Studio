// ローカル版の右の欄（D-280）。問題文の代わりに、問題 ID・経過時間（止めるボタンつき）・「自力」「解説」「解き直す」・
// 「生成器と愚直解を作る」「白紙から解き直す」・その問題のメモを出す。問題は、開いているファイルのフォルダ
// （例：abc480/abc480_a）から決まる。「記録」「メモ」の一覧から、フォルダのない問題を選んだときも、記録とメモを出す
import { useEffect, useState } from "react";
import type { ProblemId } from "../ipc/problem";
import type { ProblemMarks, SolvedBy } from "../ipc/problemMarks";
import MarkButtons from "./MarkButtons";
import { MemoEditor } from "./MemoPanel";
import ProblemClock from "./ProblemClock";

type Props = {
  id: ProblemId | null;
  // 開いているファイルのフォルダの問題か（違えば、経過時間を数えず、フォルダのボタンを出さない）
  fromFolder: boolean;
  // 開いているファイルの問題に戻る（一覧で別の問題を選んでいるときだけ）
  onBack: (() => void) | undefined;
  // 設定の「経過時間を出す」
  timer: boolean;
  marks: ProblemMarks;
  // 記録を読み終えたか。読む前にメモの欄を出すと、空の欄に書いたもので前のメモを上書きしてしまう
  marksReady: boolean;
  onMark: (id: string, solved: SolvedBy | null) => Promise<void>;
  onRetry: (id: string, on: boolean) => Promise<void>;
  onMemo: (id: string, memo: string) => Promise<void>;
  // 知らせる文を返す（やめたら null）
  onRestart: (id: ProblemId) => Promise<string | null>;
  onMakeRandom: (id: ProblemId) => Promise<string>;
  // 「記録」のタブを開く
  onOpenRecords: () => void;
};

function LocalProblemPane({
  id,
  fromFolder,
  onBack,
  timer,
  marks,
  marksReady,
  onMark,
  onRetry,
  onMemo,
  onRestart,
  onMakeRandom,
  onOpenRecords,
}: Props) {
  const [notice, setNotice] = useState<string | null>(null);
  // ボタンの処理の間（二重に押しても 2 つ始めないように）
  const [busy, setBusy] = useState(false);
  const key = id ? `${id.contest}/${id.task}` : null;
  useEffect(() => setNotice(null), [key]);

  async function run(label: string, action: () => Promise<string | null>) {
    if (busy) {
      return;
    }
    setBusy(true);
    try {
      const message = await action();
      if (message) {
        setNotice(message);
      }
    } catch (e) {
      setNotice(`${label}：${String(e)}`);
    } finally {
      setBusy(false);
    }
  }

  const records = (
    <button type="button" className="problem-link" title="「解き直し」「解説 AC」の一覧を開きます" onClick={onOpenRecords}>
      記録の一覧
    </button>
  );
  if (!id) {
    return (
      <div className="problem-empty">
        <div>問題のフォルダ（例：abc480/abc480_a）のファイルを開くと、その問題の経過時間・記録・メモを出します。フォルダは、ファイル一覧の上の「⤓」で作れます</div>
        <div className="problem-actions">{records}</div>
      </div>
    );
  }
  return (
    <div className="problem-view local-problem">
      <div className="problem-head">
        <div className="problem-title-row">
          <div className="problem-title">{id.task}</div>
          {records}
        </div>
        <div className="problem-limits">
          <ProblemClock
            task={id.task}
            enabled={timer}
            acceptedAt={null}
            onError={setNotice}
            manual={{ counting: fromFolder }}
          />
          <MarkButtons task={id.task} marks={marks} onMark={onMark} onRetry={onRetry} onError={setNotice} />
        </div>
        {fromFolder ? (
          <div className="problem-actions">
            <button
              type="button"
              className="run-button"
              aria-disabled={busy}
              title="examples/ に、ランダムテストの生成器（gen）と愚直解（naive）の雛形を、なければ作ります"
              onClick={() => void run("生成器と愚直解を作れません", () => onMakeRandom(id))}
            >
              生成器と愚直解を作る
            </button>
            <button
              type="button"
              className="run-button"
              aria-disabled={busy}
              title="今の main を old/ に移し、雛形で書き直します（先に確かめます）"
              onClick={() => void run("白紙から解き直せません", () => onRestart(id))}
            >
              白紙から解き直す
            </button>
          </div>
        ) : (
          <div className="problem-notice">
            この問題のファイルは開いていないので、経過時間は数えていません。
            {onBack && (
              <button type="button" className="problem-link" onClick={onBack}>
                開いているファイルの問題に戻る
              </button>
            )}
          </div>
        )}
      </div>
      {notice && (
        <div className="problem-notice" role="status">
          {notice}
        </div>
      )}
      {marksReady && <MemoEditor task={id.task} marks={marks} onSave={onMemo} />}
    </div>
  );
}

export default LocalProblemPane;
