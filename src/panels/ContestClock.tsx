// ツールバーの右端の残り時間（Phase 22。元の版の D-238。docs/windows-features-plan.md 5 章の決めたこと 4〜6）。
// - 開催期間を読むのは、コンテストが変わったときだけ（Rust 側の TopCache が覚える）。読めないときは何も出さない
// - 数えるのは、この部品の中で 1 秒ごと（App 全体は描き直さない）。時計は PC の時計
// - 残り時間が 0 になったら、延長に備えて 1 回だけ読み直す（読んだときにもう終わっていたものは読み直さない）
import { useEffect, useRef, useState } from "react";
import { contestPeriod, watchContestStart } from "../ipc/submit";
import { clockView, formatPeriod, needsRefresh, startWatchTarget, type Period } from "./contestClockView";

const nowSeconds = () => Math.floor(Date.now() / 1000);

type Loaded = { period: Period; fetchedAt: number; refreshed: boolean };

function ContestClock({ contest }: { contest: string | null }) {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [now, setNow] = useState(nowSeconds);
  // 今出しているコンテスト（読み終わる前に替わったら、古い結果を使わない）
  const current = useRef<string | null>(contest);

  useEffect(() => {
    current.current = contest;
    setLoaded(null);
    if (!contest) {
      return;
    }
    contestPeriod(contest, false)
      .then((period) => {
        if (current.current === contest) {
          setLoaded({ period, fetchedAt: nowSeconds(), refreshed: false });
          setNow(nowSeconds());
        }
      })
      .catch(() => {
        // 読めないときは何も出さない（理由も出さない。D-238）
      });
  }, [contest]);

  // 開始の通知（Phase 22。D-239）：始まる前のコンテストの時間を出している間、そのコンテストを Rust に伝える。
  // 替わったら・出さなくなったら、前の待ちをやめさせる（null を伝える）。
  // 始まる前かは「読んだ時刻」で決める（今の時刻で決めると、開始の時刻を過ぎた瞬間に待ちをやめさせてしまうため）
  const watchTarget = loaded ? startWatchTarget(loaded.period, loaded.fetchedAt) : null;
  useEffect(() => {
    if (!watchTarget) {
      return;
    }
    void watchContestStart(watchTarget).catch(() => {});
    return () => {
      void watchContestStart(null).catch(() => {});
    };
  }, [watchTarget, loaded?.period.start]);

  // 出すものがあるときだけ、1 秒ごとに数える
  useEffect(() => {
    if (!loaded) {
      return;
    }
    const timer = window.setInterval(() => setNow(nowSeconds()), 1000);
    return () => window.clearInterval(timer);
  }, [loaded !== null]);

  // 0 になったら 1 回だけ読み直す
  useEffect(() => {
    if (!loaded || !needsRefresh(loaded.period, loaded.fetchedAt, now, loaded.refreshed)) {
      return;
    }
    const target = loaded.period.contest;
    setLoaded({ ...loaded, refreshed: true });
    contestPeriod(target, true)
      .then((period) => {
        if (current.current === target) {
          setLoaded({ period, fetchedAt: nowSeconds(), refreshed: true });
        }
      })
      .catch(() => {
        // 読めなければ、終わったものとして何も出さない
      });
  }, [loaded, now]);

  if (!loaded) {
    return null;
  }
  const view = clockView(loaded.period, now);
  if (!view) {
    return null;
  }
  return (
    <span
      className={`contest-clock ${view.warn ? "warn" : ""}`}
      title={`${loaded.period.name}：${formatPeriod(loaded.period.start, loaded.period.end)}`}
      aria-label={`${loaded.period.contest} の${view.text}`}
    >
      {view.text}
    </span>
  );
}

export default ContestClock;
