// 問題文の欄の「ブラウザ」のタブ（D-304）。
// ページは、Rust 側が窓の上に重ねる WebKit の部品に出る。ここでは操作のボタンと、部品を置く場所（browser-page）を描き、
// その場所を Rust 側に伝える。部品はいつも画面より手前に出るので、メニューや設定の画面と重なる間は隠す
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  actBrowser,
  goBrowser,
  openBrowserOutside,
  placeBrowser,
  type BrowserPage,
  type BrowserPlace,
} from "../ipc/browser";
import { editorialUrl, type ProblemId } from "../ipc/problem";

// 重なったら、部品を隠すもの
const OVERLAYS = ".settings-backdrop, .context-menu, .breadcrumb-menu, .cm-tooltip";
// 開き始めたという知らせがこの時間届かなければ、開けなかったとみなす（ミリ秒）
const OPEN_TIMEOUT = 20000;

// 部品を置く場所。欄が隠れている・ほかのものと重なっているときは null
function placeOf(element: HTMLElement): BrowserPlace | null {
  const rect = element.getBoundingClientRect();
  if (rect.width < 1 || rect.height < 1) {
    return null;
  }
  for (const overlay of document.querySelectorAll(OVERLAYS)) {
    const other = overlay.getBoundingClientRect();
    if (
      other.left < rect.right &&
      other.right > rect.left &&
      other.top < rect.bottom &&
      other.bottom > rect.top
    ) {
      return null;
    }
  }
  return { x: rect.left, y: rect.top, width: rect.width, height: rect.height };
}

// 外から開いてほしいページ（D-306）。同じ URL でも、押すたびに別のものを渡す
export type BrowserRequest = { url: string };

type Props = {
  // 「ブラウザ」のタブを選んでいる
  active: boolean;
  problem: ProblemId | null;
  request: BrowserRequest | null;
};

function BrowserPane({ active, problem, request }: Props) {
  const areaRef = useRef<HTMLDivElement>(null);
  const [page, setPage] = useState<BrowserPage>({ url: "", title: "", loading: false });
  // 入力の途中の文字（null なら、開いているページの URL を出す）
  const [draft, setDraft] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  // 部品ができたか。部品は、場所を初めて伝えたときにできる。それまでに頼まれた URL は waiting に置く（D-306）
  const ready = useRef(false);
  const waiting = useRef<string | null>(null);
  const handled = useRef<BrowserRequest | null>(null);

  function stopTimer() {
    if (timer.current !== null) {
      clearTimeout(timer.current);
      timer.current = null;
    }
  }

  useEffect(() => {
    let cancelled = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (cancelled ? stop() : stops.push(stop));
    void listen<BrowserPage>("browser-state", (event) => {
      stopTimer();
      setPage(event.payload);
    }).then(keep);
    void listen<string>("browser-notice", (event) => {
      stopTimer();
      setNotice(event.payload);
    }).then(keep);
    return () => {
      cancelled = true;
      stopTimer();
      stops.forEach((stop) => stop());
    };
  }, []);

  // 場所が変わるたびに伝える。画面の変化は 1 回の描画につき 1 度だけ調べ、同じ場所なら伝えない
  useEffect(() => {
    const area = areaRef.current;
    if (!active || !area) {
      return;
    }
    let frame = 0;
    let last: string | null = null;
    const update = () => {
      frame = 0;
      const place = placeOf(area);
      const key = JSON.stringify(place);
      if (key === last) {
        return;
      }
      last = key;
      placeBrowser(place)
        .then((page) => {
          setPage(page);
          if (place !== null) {
            ready.current = true;
            const url = waiting.current;
            waiting.current = null;
            if (url !== null) {
              go(url);
            }
          }
        })
        .catch((e) => setNotice(String(e)));
    };
    const later = () => {
      if (frame === 0) {
        frame = requestAnimationFrame(update);
      }
    };
    const resized = new ResizeObserver(later);
    resized.observe(area);
    // メニューや設定の画面が出た・消えた・動いた
    const changed = new MutationObserver(later);
    changed.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["style", "hidden"],
    });
    window.addEventListener("resize", later);
    later();
    return () => {
      cancelAnimationFrame(frame);
      resized.disconnect();
      changed.disconnect();
      window.removeEventListener("resize", later);
      placeBrowser(null).catch(() => {});
    };
  }, [active]);

  function run(work: Promise<void>) {
    setNotice(null);
    work.catch((e) => setNotice(String(e)));
  }

  function go(input: string) {
    setDraft(null);
    stopTimer();
    timer.current = setTimeout(() => {
      setNotice("ページを開けませんでした。ネットワークと URL を確かめてください");
    }, OPEN_TIMEOUT);
    setNotice(null);
    goBrowser(input).catch((e) => {
      stopTimer();
      setNotice(String(e));
    });
  }

  useEffect(() => {
    if (request === null || handled.current === request) {
      return;
    }
    handled.current = request;
    if (ready.current) {
      go(request.url);
    } else {
      waiting.current = request.url;
    }
  }, [request]);

  const contest = problem && `https://atcoder.jp/contests/${problem.contest}`;
  const links: [string, string, string][] = problem
    ? [
        ["問題", "この問題の公式ページ", `${contest}/tasks/${problem.task}`],
        ["解説", "この問題の解説", editorialUrl(problem)],
        ["提出一覧", "この問題のみんなの提出", `${contest}/submissions?f.Task=${problem.task}`],
      ]
    : [];

  return (
    <div className="browser-pane" hidden={!active}>
      <div className="browser-bar">
        <button type="button" className="browser-button" title="戻る" aria-label="戻る" onClick={() => run(actBrowser("back"))}>
          ←
        </button>
        <button type="button" className="browser-button" title="進む" aria-label="進む" onClick={() => run(actBrowser("forward"))}>
          →
        </button>
        <button type="button" className="browser-button" title="再読み込み" aria-label="再読み込み" onClick={() => run(actBrowser("reload"))}>
          ↻
        </button>
        <form
          className="browser-form"
          onSubmit={(event) => {
            event.preventDefault();
            if (draft !== null) {
              go(draft);
            }
          }}
        >
          <input
            className="search-input browser-input"
            aria-label="URL か検索する言葉"
            placeholder="URL か検索する言葉"
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            title={page.title || undefined}
            value={draft ?? page.url}
            onFocus={(event) => event.currentTarget.select()}
            onChange={(event) => setDraft(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape" && !event.nativeEvent.isComposing) {
                setDraft(null);
              }
            }}
          />
        </form>
      </div>
      <div className="browser-links">
        {links.map(([label, hint, url]) => (
          <button key={label} type="button" className="problem-link" title={hint} onClick={() => go(url)}>
            {label}
          </button>
        ))}
        <button
          type="button"
          className="problem-link browser-outside"
          title="開いているページを、既定のブラウザで開く"
          onClick={() => run(openBrowserOutside())}
        >
          外で開く
        </button>
        {page.loading && <span className="browser-loading">読み込み中…</span>}
      </div>
      {notice && <div className="problem-notice browser-notice">{notice}</div>}
      <div className="browser-page" ref={areaRef} />
    </div>
  );
}

export default BrowserPane;
