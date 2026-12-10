// サイドバーの「コンテスト」（Phase 18 作業 4。D-218。docs/phase18/05-contest-plan.md）。
// 問題文の欄の問題のコンテストについて、問題ごとに AC・最後の判定・回数を出す。
// 読むのは、開いたとき（前に読んでから 1 分たっていれば）・コンテストが替わったとき・「更新」・ログインしたときだけ。
// IDE から出した提出は、通信せずに行に重ねる（判定を追っている間も、その表記を出す）。
// Phase 21（D-230・D-233）：続けて読んだ順位表から、順位・予想 perf・各問題の予想 diff を出す。順位表だけ読めなかったときは、前の結果を残す
// Phase 24（D-241。AC24-02）：各問題の diff は、AtCoder Problems に難易度があればそれ、なければ予想 diff
// Phase 31（D-253。AC31-03）：読んだ順位表から Rust 側が作った「追跡」の表を、onStandings で App に渡す（読む回数は同じ）
import { useEffect, useRef, useState } from "react";
import type { ProblemId } from "../ipc/problem";
import {
  contestStatus,
  openSubmissionPage,
  type ContestStatus,
  type StandingsOutcome,
  type SubmissionView,
} from "../ipc/submit";
import { problemDifficulties, type Difficulty } from "../ipc/atcoderProblems";
import { taskDifficulty } from "../past/difficulty";
import { overlaySubmissions } from "./contestStatus";
import { difficultyOf, nextStandings, rankText, ratingColor, shouldReload, type StandingsView } from "./standingsView";

type Props = {
  // 問題文の欄の問題のコンテスト。なければ null
  contest: string | null;
  // 問題文の欄の問題（その行を強調する）
  currentTask: string | null;
  // サイドバーで「コンテスト」を出している
  visible: boolean;
  loggedIn: boolean;
  // このアプリで出した提出
  submissions: SubmissionView[];
  onSelectTask: (id: ProblemId) => void;
  onLogin: () => void;
  // 中央に「過去問」のタブを開く（Phase 24。元の版の usage.md「過去問の一覧」）
  onOpenPast: () => void;
  // 「自分の提出」を読めたときの順位表の結果（Phase 31。右下の「追跡」の表を新しくする）
  onStandings: (contest: string, outcome: StandingsOutcome | null) => void;
};

type Entry = {
  status: ContestStatus | null;
  // 順位表の結果（Phase 21）
  standings: StandingsView | null;
  // 最後に読もうとしたときの知らせ
  error: string | null;
  notLoggedIn: boolean;
  // 最後に読もうとした時刻（ミリ秒）
  triedAt: number;
};

// コンテストごとに覚えておく（サイドバーを切り替えても、読み直さずに出す）
const cache = new Map<string, Entry>();

function clock(ms: number): string {
  const date = new Date(ms);
  return `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
}

function ContestView({
  contest,
  currentTask,
  visible,
  loggedIn,
  submissions,
  onSelectTask,
  onLogin,
  onOpenPast,
  onStandings,
}: Props) {
  const [entry, setEntry] = useState<Entry | null>(null);
  const [loading, setLoading] = useState(false);
  // 読む順番（遅れて届いた、前のコンテストの結果を使わない）
  const seq = useRef(0);
  // AtCoder Problems の難易度（Phase 24）。tasks は問い合わせた問題 ID を「,」でつないだもの
  const [problemsDiff, setProblemsDiff] = useState<{ tasks: string; values: Record<string, Difficulty> } | null>(
    null,
  );

  async function read(target: string) {
    const mine = ++seq.current;
    setLoading(true);
    const previous = cache.get(target)?.status ?? null;
    const previousStandings = cache.get(target)?.standings ?? null;
    let next: Entry;
    try {
      const outcome = await contestStatus(target);
      if (outcome.kind === "read") {
        onStandings(target, outcome.status.standings);
      }
      next =
        outcome.kind === "read"
          ? {
              status: outcome.status,
              standings: nextStandings(previousStandings, outcome.status.standings),
              error: null,
              notLoggedIn: false,
              triedAt: Date.now(),
            }
          : outcome.kind === "notLoggedIn"
            ? { status: previous, standings: previousStandings, error: null, notLoggedIn: true, triedAt: Date.now() }
            : {
                status: previous,
                standings: previousStandings,
                error: outcome.message,
                notLoggedIn: false,
                triedAt: Date.now(),
              };
    } catch (e) {
      next = { status: previous, standings: previousStandings, error: String(e), notLoggedIn: false, triedAt: Date.now() };
    }
    cache.set(target, next);
    if (mine === seq.current) {
      setEntry(next);
      setLoading(false);
    }
  }

  // 開いたとき・コンテストが替わったとき。前に読んでから 1 分たっていなければ、覚えているものを出す
  useEffect(() => {
    if (!visible || !contest) {
      return;
    }
    const cached = cache.get(contest);
    if (cached && !shouldReload(cached.triedAt, Date.now())) {
      seq.current += 1;
      setEntry(cached);
      setLoading(false);
      return;
    }
    setEntry(cached ?? null);
    void read(contest);
  }, [visible, contest]);

  // ログインしたら、ログインを促していたときだけ読み直す
  useEffect(() => {
    if (loggedIn && visible && contest && entry?.notLoggedIn) {
      void read(contest);
    }
  }, [loggedIn]);

  // 行が決まったら、その問題の AtCoder Problems の難易度を読む（保存から 24 時間は読み直さない。ID は送らない）
  const taskIds = entry?.status && entry.status.contest === contest ? entry.status.tasks.map((t) => t.task).join(",") : "";
  useEffect(() => {
    if (!visible || taskIds === "" || problemsDiff?.tasks === taskIds) {
      return;
    }
    let cancelled = false;
    problemDifficulties(taskIds.split(","))
      .then((view) => {
        if (!cancelled) {
          setProblemsDiff({ tasks: taskIds, values: view.values });
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [visible, taskIds]);

  if (!contest) {
    return (
      <div className="contest-view">
        <div className="sidebar-title">コンテスト</div>
        <p className="contest-note">問題文の欄で問題を選ぶと、そのコンテストの提出状況が出ます。</p>
        <button type="button" className="contest-link" onClick={onOpenPast}>
          過去問の一覧
        </button>
      </div>
    );
  }
  const status = entry?.status && entry.status.contest === contest ? entry.status : null;
  const tasks = status ? overlaySubmissions(status.tasks, contest, submissions) : [];
  const standings = status ? (entry?.standings ?? null) : null;
  const summary = standings?.summary ?? null;
  // 予想 diff は、出せるコンテスト（理由がない）のときだけ使う
  const showPredicted = summary !== null && summary.note === null;
  const problemsValues = problemsDiff?.tasks === taskIds ? problemsDiff.values : {};
  const difficulties = new Map(
    tasks.map((task) => [
      task.task,
      taskDifficulty(problemsValues[task.task], showPredicted ? difficultyOf(summary, task.task) : null),
    ]),
  );
  // diff の列は、どれかの問題に diff があるときか、予想 diff を出せるときに出す
  const showDifficulty = showPredicted || [...difficulties.values()].some((d) => d !== null);
  return (
    <div className="contest-view">
      <div className="contest-header">
        <span className="sidebar-title contest-title">{contest} の提出状況</span>
        <button type="button" className="contest-refresh" disabled={loading} onClick={() => void read(contest)}>
          更新
        </button>
      </div>
      <div className="contest-meta">
        {loading ? "読んでいます…" : status ? `${clock(status.readAtMs)} に読みました` : ""}
        {status?.truncated && `（新しい ${status.pages} ページ分だけを見ました）`}
      </div>
      {entry?.notLoggedIn && (
        <div className="contest-login">
          <p className="contest-note">ログインすると提出状況が出ます。</p>
          <button type="button" className="settings-button" onClick={onLogin}>
            ログイン
          </button>
        </div>
      )}
      {entry?.error && (
        <p className="contest-error" role="alert">
          {entry.error}
        </p>
      )}
      {standings && (
        <div className="contest-standings">
          {standings.notStarted && <p className="contest-note">コンテストが始まる前なので、順位表は読みません。</p>}
          {summary && (
            <>
              <div className="contest-rank">{rankText(summary.mine)}</div>
              {summary.performance !== null && (
                <div className="contest-perf">
                  予想 perf{" "}
                  <span className="contest-rating" style={{ color: ratingColor(summary.performance) }}>
                    {summary.performance}
                  </span>
                  （近似）
                </div>
              )}
              {summary.note && <p className="contest-note">{summary.note}</p>}
            </>
          )}
          {standings.error && (
            <p className="contest-error" role="alert">
              順位表：{standings.error}
            </p>
          )}
        </div>
      )}
      <ul className="contest-tasks">
        {tasks.map((task) => {
          const mark = task.accepted ? "✓" : task.count > 0 ? "✗" : "・";
          const state = task.accepted ? "accepted" : task.count > 0 ? "tried" : "none";
          const verdict = task.accepted ? "AC" : task.last ? `${task.last}（${task.count} 回）` : "未提出";
          const difficulty = difficulties.get(task.task) ?? null;
          return (
            <li key={task.task}>
              <button
                type="button"
                className={`contest-task contest-task-${state} ${task.task === currentTask ? "current" : ""}`}
                title={`${task.label ? `${task.label} - ` : ""}${task.title}`}
                onClick={() => onSelectTask({ contest, task: task.task })}
              >
                <span className="contest-mark" aria-hidden="true">
                  {mark}
                </span>
                <span className="contest-label">{task.label}</span>
                <span className="contest-name">{task.title}</span>
                <span className="contest-verdict">{verdict}</span>
                {showDifficulty && (
                  <span
                    className="contest-diff"
                    title={difficulty?.tip}
                    style={difficulty !== null ? { color: ratingColor(difficulty.value) } : undefined}
                  >
                    {difficulty !== null ? `diff ${difficulty.label}` : "—"}
                  </span>
                )}
              </button>
            </li>
          );
        })}
      </ul>
      <button
        type="button"
        className="contest-link"
        onClick={() => void openSubmissionPage(contest, null).catch(() => {})}
      >
        自分の提出を開く
      </button>
      <button type="button" className="contest-link" onClick={onOpenPast}>
        過去問の一覧
      </button>
    </div>
  );
}

export default ContestView;
