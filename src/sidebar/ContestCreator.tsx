import { useEffect, useRef, useState, type FormEvent } from "react";
import {
  cancelReservation,
  createContestPackages,
  newReservationToken,
  openContestPage,
  registerRated as sendRegistration,
  reserveContest,
  stopScaffold,
  type ContestCreated,
  type PackageResult,
  type RegisterView,
  type ScaffoldEvent,
} from "../ipc/scaffold";
import { atcoderSession, contestPeriod } from "../ipc/submit";
import { ContestDone, PackageResults, firstMain } from "./ContestResults";

// 「コンテストを作る」（Phase 7a。D-151、docs/phase7/01-pre-start.md §3.3）。ファイル一覧の上の段に出す。
// コンテスト ID を入れて「作る」を押すと、問題の一覧を読み、問題ごとのパッケージを作業領域の直下に作る。
// 開始前で読めなかったら、開催期間を読み、24 時間以内なら「開始したら作る（予約）」を出す（Phase 43。D-267）。
// 予約すると Rust 側が開始の 1 秒後まで待って作る。待っている間も、この部品が答えを待つ（閉じても続く）

// 設定の「予約したときに Rated で参加登録する」がオンなら、予約と同時に参加登録も送る（Phase 57。D-302）。
// 登録は予約と別のもので、予約を取り消しても残る

// 開始までこれより先のコンテストは予約しない（Rust 側の reserve.rs の MAX_AHEAD_SECS と同じ）
const MAX_AHEAD_SECS = 24 * 3600;

type Running = {
  kind: "running";
  contest: string;
  // total は一覧を読むまで null。current は今取っている問題
  total: number | null;
  current: { index: number; task: string } | null;
  results: PackageResult[];
  stopping: boolean;
};

type Phase =
  | { kind: "idle" }
  | Running
  | { kind: "done"; created: ContestCreated }
  // reserve は、予約できるときの開始時刻（UNIX 時間の秒）
  | { kind: "error"; message: string; reserve?: { contest: string; start: number } }
  | { kind: "cancelled"; contest: string };

// 予約して、開始を待っている（待っている間も、ほかのコンテストを作れる）。retry は読み直しを待っているときの知らせ
type Reservation = {
  contest: string;
  // 取り消すときに渡す番号（B-2）
  token: number;
  start: number;
  retry: string | null;
  loggedOut: boolean;
  cancelling: boolean;
};

// 参加登録。view は結果（送っている間は null）
type Registration = { contest: string; view: RegisterView | null };

type Props = {
  // 閉じている（作っている途中・予約している間でも、閉じて続けられる）
  hidden: boolean;
  // 入力欄の初めの値（今の問題のコンテスト）
  initialContest: string;
  // 作り終えた（止めたときも）。first は、作れた最初の問題の src/main.rs（なければ null）
  onCreated: (first: string | null) => void;
  // 予約したときに、Rated で参加登録する（設定。既定はオフ）
  registerRated: boolean;
  // 予約した・予約が終わった（null）。ツールバーに予約を出すのに使う。token は取り消すときに渡す番号
  onReserve: (reservation: { contest: string; token: number } | null) => void;
  onClose: () => void;
};

// 「2026-11-14 21:00」
export function formatStart(seconds: number): string {
  const d = new Date(seconds * 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}`;
}

// 作っている間の知らせを、表示に足す
function applyEvent(current: Phase, event: ScaffoldEvent): Phase {
  if (current.kind !== "running") {
    return current;
  }
  switch (event.type) {
    case "listed":
      return { ...current, total: event.total };
    case "started":
      return { ...current, total: event.total, current: { index: event.index, task: event.task } };
    case "finished":
      return { ...current, current: null, results: [...current.results, event.result] };
  }
}

function runningOf(contest: string): Running {
  return { kind: "running", contest, total: null, current: null, results: [], stopping: false };
}

function ContestCreator({ hidden, initialContest, registerRated, onCreated, onReserve, onClose }: Props) {
  const [contest, setContest] = useState(initialContest);
  const [phase, setPhase] = useState<Phase>({ kind: "idle" });
  const [reservation, setReservation] = useState<Reservation | null>(null);
  const [registration, setRegistration] = useState<Registration | null>(null);
  const running = phase.kind === "running";
  const inputRef = useRef<HTMLInputElement>(null);
  // 予約の番号（閉じる・フォルダを変えるなどで、この部品がなくなるときに取り消す）。予約していなければ null
  const reservedRef = useRef<number | null>(null);
  // 今の「作っている」は予約から始めたもの（止めるときは予約を取り消す）
  const fromReservationRef = useRef(false);
  const onReserveRef = useRef(onReserve);
  onReserveRef.current = onReserve;

  // 開いたら、入力欄に移る
  useEffect(() => {
    if (!hidden) {
      inputRef.current?.focus();
    }
  }, [hidden]);

  useEffect(
    () => () => {
      if (reservedRef.current !== null) {
        cancelReservation(reservedRef.current).catch(() => {});
        reservedRef.current = null;
        onReserveRef.current(null);
      }
    },
    [],
  );

  function finished(created: ContestCreated) {
    setPhase({ kind: "done", created });
    onCreated(firstMain(created));
  }

  // 読めなかったとき。開始前なら、開催期間を読んで予約できるか決める（トップページ。覚えてあれば読まない）
  async function failed(id: string, message: string) {
    let period;
    try {
      period = await contestPeriod(id);
    } catch {
      setPhase({ kind: "error", message });
      return;
    }
    const now = Date.now() / 1000;
    if (now >= period.start) {
      setPhase({ kind: "error", message });
      return;
    }
    const head = `${id} は ${formatStart(period.start)} に始まります。開始前は問題の一覧を読めません`;
    if (period.start - now > MAX_AHEAD_SECS) {
      setPhase({ kind: "error", message: `${head}（開始まで 24 時間より先のコンテストは予約できません）` });
      return;
    }
    setPhase({ kind: "error", message: head, reserve: { contest: id, start: period.start } });
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const id = contest.trim();
    if (!id || running) {
      return;
    }
    setPhase(runningOf(id));
    try {
      const created = await createContestPackages(id, (event) => setPhase((current) => applyEvent(current, event)));
      finished(created);
    } catch (e) {
      await failed(id, String(e));
    }
  }

  // 参加登録を送る。結果は、あとから別のコンテストを予約していれば出さない
  function register(id: string) {
    const sending: Registration = { contest: id, view: null };
    setRegistration(sending);
    const show = (view: RegisterView) =>
      setRegistration((current) => (current === sending ? { contest: id, view } : current));
    sendRegistration(id).then(show, (e) => show({ kind: "incomplete", message: String(e) }));
  }

  // withRegistration は、押したボタンに「参加登録」と書いてあったか
  async function reserve(id: string, start: number, withRegistration: boolean) {
    // 参加登録は、予約できたあとに 1 回だけ送る（開始が遅れて待ち直すときは送らない）
    let registering = withRegistration;
    setRegistration(null);
    const token = newReservationToken();
    setPhase({ kind: "idle" });
    setReservation({ contest: id, token, start, retry: null, loggedOut: false, cancelling: false });
    reservedRef.current = token;
    onReserve({ contest: id, token });
    try {
      const created = await reserveContest(
        id,
        token,
        (event) => {
          switch (event.type) {
            case "waiting":
              if (registering) {
                registering = false;
                register(id);
              }
              // 予約できた。ログインしていなければ知らせる（予約はそのまま）
              atcoderSession()
                .then((view) => {
                  if (!view.loggedIn) {
                    setReservation((current) => current && { ...current, loggedOut: true });
                  }
                })
                .catch(() => {});
              // 開始が遅れて、読み直した開始時刻で待ち直すときも来る（B-4）
              setReservation(
                (current) =>
                  current && {
                    ...current,
                    start: event.start,
                    retry:
                      event.start !== current.start ? "開始が遅れたので、新しい開始時刻まで待ちます" : current.retry,
                  },
              );
              break;
            case "retrying":
              setReservation(
                (current) =>
                  current && {
                    ...current,
                    retry: `問題の一覧をまだ読めません（${event.message}）。${event.wait} 秒あとに読み直します（${event.attempt} 回目）`,
                  },
              );
              break;
            case "waitingScaffold":
              setReservation(
                (current) =>
                  current && { ...current, retry: "ほかのコンテストを作っているので、作り終えるのを待っています" },
              );
              break;
            case "creating":
              // ここからは「コンテストを作る」と同じに出す
              setReservation(null);
              fromReservationRef.current = true;
              setPhase(runningOf(id));
              break;
          }
        },
        (event) => setPhase((current) => applyEvent(current, event)),
      );
      if (created) {
        finished(created);
      } else {
        setPhase({ kind: "cancelled", contest: id });
      }
    } catch (e) {
      setPhase({ kind: "error", message: String(e) });
    } finally {
      reservedRef.current = null;
      fromReservationRef.current = false;
      setReservation(null);
      onReserve(null);
    }
  }

  function stop() {
    setPhase((current) => (current.kind === "running" ? { ...current, stopping: true } : current));
    // 予約から作っているときは、取り消すと止まる
    const token = reservedRef.current;
    (fromReservationRef.current && token !== null ? cancelReservation(token) : stopScaffold()).catch(() => {});
  }

  function cancel() {
    if (!reservation) {
      return;
    }
    setReservation({ ...reservation, cancelling: true });
    cancelReservation(reservation.token).catch(() => {});
  }

  return (
    <div className="contest-creator" hidden={hidden}>
      <form className="contest-creator-form" onSubmit={(event) => void submit(event)}>
        <input
          ref={inputRef}
          className="contest-creator-input"
          value={contest}
          placeholder="コンテスト ID（例：abc480）"
          aria-label="作るコンテストの ID"
          spellCheck={false}
          disabled={running}
          onChange={(event) => setContest(event.target.value)}
        />

        {running ? (
          <button
            type="button"
            className="run-button contest-creator-button"
            aria-disabled={phase.stopping}
            onClick={stop}
          >
            {phase.stopping ? "止めています…" : "止める"}
          </button>
        ) : (
          <button type="submit" className="run-button contest-creator-button">
            作る
          </button>
        )}
        <button
          type="button"
          className="file-tree-action"
          title="閉じる"
          aria-label="閉じる"
          onClick={onClose}
        >
          ×
        </button>
      </form>
      {phase.kind === "running" && (
        <>
          <div className="contest-creator-status">
            {phase.total === null
              ? `${phase.contest} の問題の一覧を読んでいます…`
              : phase.current
                ? `${phase.current.index + 1} / ${phase.total}：${phase.current.task}`
                : `${phase.results.length} / ${phase.total}`}
          </div>
          <PackageResults results={phase.results} />
        </>
      )}
      {phase.kind === "done" && <ContestDone created={phase.created} />}
      {phase.kind === "error" && (
        <>
          <div className="contest-creator-status failed" role="alert">
            {phase.message}
          </div>
          {phase.reserve && (
            <button
              type="button"
              className="run-button contest-creator-reserve"
              onClick={() => phase.reserve && void reserve(phase.reserve.contest, phase.reserve.start, registerRated)}
            >
              {registerRated ? "予約して Rated で参加登録" : "開始したら作る（予約）"}
            </button>
          )}
        </>
      )}
      {reservation && (
        <div className="contest-creator-reservation">
          <div className="contest-creator-status">
            予約：{reservation.contest} を、開始（{formatStart(reservation.start)}）の 1 秒後に作ります。アプリを閉じると予約は消えます
            <button
              type="button"
              className="contest-creator-cancel"
              aria-disabled={reservation.cancelling}
              onClick={cancel}
            >
              {reservation.cancelling ? "取り消しています…" : "取り消す"}
            </button>
          </div>
          {reservation.retry && <div className="contest-creator-note">{reservation.retry}</div>}
          {reservation.loggedOut && (
            <div className="contest-creator-status failed" role="alert">
              開催中のコンテストは、ログインしていないと読めません。開始までにログインしてください（予約はそのままです）
            </div>
          )}
        </div>
      )}
      {phase.kind === "cancelled" && (
        <div className="contest-creator-status">{phase.contest} の予約を取り消しました</div>
      )}
      {registration && (
        <div className="contest-creator-reservation">
          {registration.view === null ? (
            <div className="contest-creator-status">{registration.contest} に Rated で参加登録しています…</div>
          ) : (
            <>
              <div
                className={
                  registration.view.kind === "registered" || registration.view.kind === "already"
                    ? "contest-creator-status"
                    : "contest-creator-status failed"
                }
                role="alert"
              >
                {registration.view.message}
              </div>
              {phase.kind === "cancelled" &&
                phase.contest === registration.contest &&
                registration.view.kind !== "notSent" && (
                  <div className="contest-creator-status failed" role="alert">
                    参加登録は残っています。取り消すなら、開始までに公式ページで取り消してください
                  </div>
                )}
              <button
                type="button"
                className="run-button contest-creator-reserve"
                onClick={() => openContestPage(registration.contest).catch(() => {})}
              >
                公式ページを開く
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}

export default ContestCreator;
