import type { EditorState, Text } from "@codemirror/state";
import { useCallback, useEffect, useRef, useState } from "react";
import "./styles/tokens.css";
import "./App.css";
import { ONLINE } from "./edition";
import Splitter from "./layout/Splitter";
import {
  ACTIVITYBAR_WIDTH,
  BOTTOM_PANEL_RATIO,
  BOTTOM_RIGHT_PANEL_RATIO,
  CENTER_MIN,
  PANEL_MIN_HEIGHT,
  RIGHT_COLUMN_MIN,
  RIGHT_COLUMN_WIDTH,
  SIDEBAR_MIN,
  SIDEBAR_WIDTH,
  clamp,
  fitColumns,
  shouldCollapse,
} from "./layout/sizes";
import { findCommand, isImeKey, setKeyBindings, withShortcut } from "./keybindings";
import { listen } from "@tauri-apps/api/event";
import {
  cancelClose,
  finishClose,
  loadAppState,
  reloadSettings,
  saveAppState,
  DEFAULT_ATCODER_PROBLEMS_SETTINGS,
  DEFAULT_STANDINGS_SETTINGS,
  DEFAULT_NOTIFY_SETTINGS,
  DEFAULT_DISCORD_SETTINGS,
  DEFAULT_PROBLEM_SETTINGS,
  DEFAULT_PYTHON_SETTINGS,
  type Appearance,
  type ProblemSettings,
  type PythonChoice,
  type PythonSettings,
  type SettingsView,
  type SubmitSettings,
  type NotifySettings,
  type DiscordSettings,
  type AtcoderProblemsSettings,
  type StandingsSettings,
} from "./ipc/state";
import { useDiscord, type DiscordStatus } from "./ipc/discord";
import SettingsDialog from "./settings/SettingsDialog";
import SettingsEditor from "./settings/SettingsEditor";
import PaneBoundary from "./layout/PaneBoundary";
import { placeToolbarTips, scrollToolbarSideways } from "./layout/toolbarScroll";
import type { Command } from "./keybindings";
import { applyAppearance } from "./appearance";
import Editor, {
  activeEditorTarget,
  remeasureEditor,
  toggleBreakpointAtCursor,
  type Reveal,
  type StoppedLine,
} from "./editor/Editor";
import {
  allBreakpoints,
  clearAllBreakpoints,
  removeBreakpoint,
  renameBreakpoints,
  setBreakpoints,
  subscribeBreakpoints,
} from "./editor/breakpoints";
import FileTree from "./sidebar/FileTree";
import ContestCreator from "./sidebar/ContestCreator";
import LocalContestCreator from "./sidebar/LocalContestCreator";
import SearchView from "./sidebar/SearchView";
import { importVscodeSnippets, reloadSnippets, snippetsFile } from "./ipc/snippets";
import type { SnippetsViews } from "./settings/SettingsDialog";
import { setSnippets } from "./editor/snippets";
import TabBar from "./editor/TabBar";
import Breadcrumbs from "./editor/Breadcrumbs";
import ContestView from "./sidebar/ContestView";
import type { LensId, LensItem } from "./editor/codeLens";
import HeatBanner from "./panels/HeatBanner";
import TraceView from "./panels/TraceView";
import { useTabs } from "./editor/useTabs";
import {
  askDiscardChanges,
  fileStamps,
  locateSource,
  trustWorkspace,
  openWorkspace,
  resolveTarget,
  saveExpected,
  type Language,
  type Target,
} from "./ipc/workspace";
import BottomPanel, { type PanelTab } from "./panels/BottomPanel";
import ProblemPane from "./panels/ProblemPane";
import BrowserPane, { type BrowserRequest } from "./panels/BrowserPane";
import ProblemSelector from "./panels/ProblemSelector";
import ContestClock from "./panels/ContestClock";
import VirtualClock from "./panels/VirtualClock";
import { virtualState, type VirtualFile } from "./ipc/virtualContest";
import PastProblems from "./panels/PastProblems";
import RecordsView from "./panels/RecordsView";
import LocalProblemPane from "./panels/LocalProblemPane";
import {
  addTestCase,
  problemChoice,
  packageProblem,
  setProblemChoice,
  type ProblemId,
} from "./ipc/problem";
import { appendLog, describeFinish, type LogEntry } from "./panels/runLog";
import { mergeCase, summarizeCases, summarizeInteractive, testTitle } from "./panels/testCases";
import { appKey, appName, isAppKey, isReadOnlyKey } from "./editor/readOnlyKey";
import {
  findAllReferences,
  formatActiveDocument,
  formatBeforeSave,
  setPythonFormatOnSave,
  goToDefinition,
  renameAtCursor,
  showSignature,
  restartLsp,
  setFileOpener,
  subscribeLsp,
  type LspStatus,
} from "./editor/lsp";
import type { TestState } from "./panels/TestResults";
import GraphView, { type GraphRequest } from "./panels/GraphView";
import {
  startComplexity,
  startInteractive,
  startRecording,
  startRandom,
  startRun,
  stopRun,
  type CaseResult,
  type Diagnostic,
  type Profiled,
  type ProfileInput,
  type RunEvent,
  type Traced,
} from "./ipc/run";
import { clearHistory, loadHistory, type HistoryEntry } from "./ipc/history";
import { startDebug, type FrameView, type StepAction } from "./ipc/debug";
import RunButtons from "./panels/RunButtons";
import {
  UNTRUSTED,
  caseRunBlock,
  copyButton,
  debugButtons,
  runButtons,
  type ButtonView,
  submitButton,
  type RunState,
} from "./panels/runState";
import DebugPanel from "./panels/DebugPanel";
import { useDebug } from "./panels/useDebug";
import { debugEvaluate } from "./ipc/debug";
import { appendConsole, consoleKindOf, type ConsoleEntry, type ConsoleKind } from "./panels/debugView";
import BottomRightPanel, { type BottomRightTab } from "./panels/BottomRightPanel";
import FollowPanel, { followEntryAfter, type FollowEntry } from "./panels/FollowPanel";
import SubmissionPanel, { upsertSubmission, type SubmitNotice } from "./panels/SubmissionPanel";
import { copyText } from "./panels/copyText";
import { askRestartPackage, cancelReservation, copySource, createRandomPrograms, kpCppSource, restartPackage } from "./ipc/scaffold";
import { problemMarks, setProblemMark, setProblemMemo, setProblemRetry, type ProblemMarks, type SolvedBy } from "./ipc/problemMarks";
import MemoPanel from "./panels/MemoPanel";
import { saveMemoDrafts, unsavedMemos } from "./panels/memoDrafts";
import LibraryView from "./sidebar/LibraryView";
import { addLibraryDependency, planLibraryInsert, type Library, type LibraryItem } from "./ipc/library";
import { isCppPath, isKpPath, isPythonPath } from "./editor/language";
import { joiKindOf, type JoiKind } from "./ipc/atcoderProblems";
import {
  atcoderLogin,
  atcoderLogout,
  atcoderSession,
  atcoderSubmissions,
  atcoderSubmit,
  passedSampleTest,
  contestStandings,
  onSession,
  onSubmission,
  openSubmissionPage,
  openSubmitPage,
  refreshSubmission,
  type SessionView,
  type StandingsOutcome,
  type SubmissionView,
  type ContestStatus,
} from "./ipc/submit";

// ファイルのアイコン（アイコンのライブラリは使わない。D-031）
function FilesIcon() {
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      <path d="M8 3h7l4 4v11H8z" />
      <path d="M15 3v4h4" />
      <path d="M5 7v14h11" />
    </svg>
  );
}

// アクティビティバーの「検索」（Phase 12 作業 1。D-182）。虫眼鏡
function SearchIcon() {
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      <circle cx="10.5" cy="10.5" r="6" />
      <path d="M15 15l5.5 5.5" />
    </svg>
  );
}

// アクティビティバーの「実行とデバッグ」（Phase 12 作業 1。D-182）。再生の三角と虫
function DebugIcon() {
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      <path d="M5 4l9 6-9 6z" />
      <ellipse cx="17.5" cy="16.5" rx="2.8" ry="3.5" />
      <path d="M14 14.5h-1.5M21 14.5h1.5M14 18.5h-1.5M21 18.5h1.5M17.5 13v7" />
    </svg>
  );
}

// アクティビティバーの「コンテスト」（Phase 18 作業 4。D-218）。旗
function ContestIcon() {
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      <path d="M6 21V3" />
      <path d="M6 4h12l-3 4.5 3 4.5H6" />
    </svg>
  );
}

// アクティビティバーの「メモ」（Phase 39。D-263）。鉛筆
function MemoIcon() {
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      <path d="M4 20l1-4L16.5 4.5a2.1 2.1 0 0 1 3 3L8 19z" />
      <path d="M14.5 6.5l3 3" />
    </svg>
  );
}

// アクティビティバーの「ライブラリ」（Phase 46。D-271）。開いた本
function LibraryIcon() {
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      <path d="M12 6.5C10 5 7 4.5 3.5 5v13c3.5-.5 6.5 0 8.5 1.5 2-1.5 5-2 8.5-1.5V5C17 4.5 14 5 12 6.5z" />
      <path d="M12 6.5v13" />
    </svg>
  );
}

// アクティビティバーの下端の「設定」（Phase 8 作業 6。D-159）。歯車
function SettingsIcon() {
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      <circle cx="12" cy="12" r="3" />
      <path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1" />
      <circle cx="12" cy="12" r="6.5" />
    </svg>
  );
}

// Discord に表示しているか（D-303）。ゲームのコントローラーと、つながっているときの点
function DiscordIcon() {
  return (
    <svg
      width="24"
      height="24"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      <path d="M7.5 7h9a4 4 0 0 1 3.9 3.1l1 4.6a2.4 2.4 0 0 1-4.2 2L15.5 15h-7l-1.7 1.7a2.4 2.4 0 0 1-4.2-2l1-4.6A4 4 0 0 1 7.5 7z" />
      <path d="M8.5 9.5v3M7 11h3M14.5 11h.01M17 11h.01" strokeLinecap="round" />
      <circle className="discord-dot" cx="20" cy="5" r="3" stroke="none" />
    </svg>
  );
}

function discordText(status: DiscordStatus): string {
  switch (status.state) {
    case "connected":
      return "Discord に表示しています";
    case "failed":
      return `Discord に表示できません：${status.message}`;
    default:
      return "Discord につないでいます（Discord のアプリを起動してください）";
  }
}

// settings.json の中身（キー割り当て・見た目）を使う（D-052・D-159）。読めなかったものがあれば、知らせの文を返す
function applySettings(settings: SettingsView): string | null {
  const { unknown, duplicates } = setKeyBindings(settings.keyBindings);
  const badBindings = [...settings.invalidKeyBindings, ...unknown];
  const badAppearance = [...settings.appearanceProblems, ...applyAppearance(settings.appearance)];
  // 文字の大きさが変わったときに、エディタの行の高さを測り直す
  remeasureEditor();
  const messages: string[] = [];
  if (badBindings.length > 0) {
    messages.push(
      `settings.json のキー割り当てのうち、読めないものがあったので、初期の割り当てを使います：${badBindings.join("、")}`,
    );
  }
  if (duplicates.length > 0) {
    messages.push(
      `settings.json で、同じキーが 2 つのコマンドに割り当てられています（先のものを使います）：${duplicates.join("、")}`,
    );
  }
  if (badAppearance.length > 0) {
    messages.push(`settings.json の次の項目を読めないので、既定の値を使います：${badAppearance.join("、")}`);
  }
  return messages.length > 0 ? messages.join("\n") : null;
}

const LSP_STATUS_TEXT: Record<Exclude<LspStatus, "none">, string> = {
  starting: "読み込み中",
  ready: "準備完了",
  stopped: "停止",
  failed: "起動に失敗",
};

// 中央のファイルでないタブの種類（D-242・D-246・Phase 49）と、タブの名前
type ExtraKind = "past" | "settings" | "graph" | "trace";
const EXTRA_KINDS: ExtraKind[] = ["past", "settings", "graph", "trace"];
// ローカル版の past は「記録」（「解き直し」「解説 AC」の一覧だけ。D-280）
const EXTRA_LABELS: Record<ExtraKind, string> = { past: ONLINE ? "過去問" : "記録", settings: "設定", graph: "グラフ", trace: "移り変わり" };

// 横幅を変えられる列（ファイル一覧・右列）の状態
type ColumnState = { width: number; visible: boolean };
// サイドバーの中身（Phase 12 作業 1。D-182）。エクスプローラー（ファイル一覧）・検索・実行とデバッグ・
// コンテスト（Phase 18 作業 4。D-218）・メモ（Phase 39。D-263）・ライブラリ（Phase 46。D-271）
type SidebarView = "files" | "search" | "debug" | "contest" | "memo" | "library";
// command は、マウスを乗せたときにキーを出すのに使う（D-245）
const ALL_SIDEBAR_VIEWS: { view: SidebarView; label: string; command: Command }[] = [
  { view: "files", label: "エクスプローラー", command: "showExplorer" },
  { view: "search", label: "検索", command: "showSearch" },
  { view: "debug", label: "実行とデバッグ", command: "showDebug" },
  { view: "contest", label: "コンテスト", command: "showContest" },
  { view: "memo", label: "メモ", command: "showMemo" },
  { view: "library", label: "ライブラリ", command: "showLibrary" },
];
// ローカル版には「コンテスト」がない（D-280）
const SIDEBAR_VIEWS = ALL_SIDEBAR_VIEWS.filter(({ view }) => ONLINE || view !== "contest");
function SidebarIcon({ view }: { view: SidebarView }) {
  switch (view) {
    case "files":
      return <FilesIcon />;
    case "search":
      return <SearchIcon />;
    case "debug":
      return <DebugIcon />;
    case "contest":
      return <ContestIcon />;
    case "memo":
      return <MemoIcon />;
    case "library":
      return <LibraryIcon />;
  }
}
// エディタのタブの言語（ライブラリの一覧の言語に使う。Phase 46。D-271）
function editorLanguageOf(path: string): "rust" | "cpp" | "python" | null {
  if (isCppPath(path)) {
    return "cpp";
  }
  if (isPythonPath(path)) {
    return "python";
  }
  return path.endsWith(".rs") ? "rust" : null;
}

function sidebarViewOf(value: string): SidebarView {
  return SIDEBAR_VIEWS.find((item) => item.view === value)?.view ?? "files";
}
// 上下に分けた列の下側のペイン（下部パネル・右下パネル）の状態。ratio は列の高さに対する割合
type PanelState = { ratio: number; visible: boolean };

// 境界線の位置から、下側のペインの高さを決める。下限の半分より小さければ折りたたむ
function panelFromDrag(column: HTMLElement, clientY: number): PanelState | null {
  const rect = column.getBoundingClientRect();
  if (rect.height <= 0) {
    return null;
  }
  const height = rect.bottom - clientY;
  if (shouldCollapse(height, PANEL_MIN_HEIGHT)) {
    return null;
  }
  const clamped = clamp(height, PANEL_MIN_HEIGHT, rect.height - PANEL_MIN_HEIGHT);
  return { ratio: clamped / rect.height, visible: true };
}

// アプリのフォルダの settings.json の名前（タブのキーは appKey(SETTINGS_JSON)。D-247）
const SETTINGS_JSON = "settings.json";

function App() {
  const [sidebar, setSidebar] = useState<ColumnState>({
    width: SIDEBAR_WIDTH,
    visible: true,
  });
  const [sidebarView, setSidebarView] = useState<SidebarView>("files");
  // 言語ごとの、今読めているスニペットと、ファイルを読めなかったときの理由（設定の画面の「スニペット」に出す。D-187・D-213）
  const [snippetsView, setSnippetsView] = useState<SnippetsViews>({
    rust: { loaded: null, error: null },
    cpp: { loaded: null, error: null },
    python: { loaded: null, error: null },
    kp: { loaded: null, error: null },
  });
  // 「検索」を出すように頼んだ回数と、そのときエディタで選んでいた文字（Phase 12 作業 2。D-183）
  const [searchRequest, setSearchRequest] = useState<{ seq: number; text: string | null }>({ seq: 0, text: null });
  const [rightColumn, setRightColumn] = useState<ColumnState>({
    width: RIGHT_COLUMN_WIDTH,
    visible: true,
  });
  const [bottomPanel, setBottomPanel] = useState<PanelState>({
    ratio: BOTTOM_PANEL_RATIO,
    visible: true,
  });
  const [bottomRightPanel, setBottomRightPanel] = useState<PanelState>({
    ratio: BOTTOM_RIGHT_PANEL_RATIO,
    visible: true,
  });
  // エディタのミニマップを開いているか（D-279。すべてのタブで共通）
  const [minimapVisible, setMinimapVisible] = useState(true);
  // 「移り変わり」のタブの、左のコードの幅の割合（D-291）
  const [traceRatio, setTraceRatio] = useState(0.4);

  const centerColumnRef = useRef<HTMLDivElement>(null);
  const rightColumnRef = useRef<HTMLDivElement>(null);

  // 作業領域とファイル（作業 4）、タブ（作業 4b）
  const [workspaceName, setWorkspaceName] = useState<string | null>(null);
  // フォルダを開いた回数。ファイル一覧を、同じ名前の別のフォルダでも作り直すのに使う（D-166）
  const [workspaceSeq, setWorkspaceSeq] = useState(0);
  // 作業領域を信頼しているか（D-128）。信頼していなければ、rust-analyzer・実行・サンプルテストを使わない
  // （Rust 側でも拒否する）。「信頼しない」も記録し、次からは聞かない。サイドバーの上の「信頼する…」で信頼し直せる（D-172）
  const [trusted, setTrusted] = useState(false);
  // フォルダを開いていて、信頼していない（フォルダを開く前は、信頼の問題ではない）
  const untrusted = workspaceName !== null && !trusted;
  const [error, setError] = useState<string | null>(null);
  // 今使っている見た目（settings.json。D-159）と、設定の画面（作業 6b）。settingsSeq は、
  // 窓に戻って settings.json を読み直したときに進め、開いている設定の画面に読み直させる
  const [appearance, setAppearance] = useState<Appearance | null>(null);
  // 提出の設定（D-162）。画面は「提出の前のサンプルテスト」を動かすかと、設定の画面に使う。送るかは Rust 側が決める
  const [submitSettings, setSubmitSettings] = useState<SubmitSettings>({
    testBeforeSubmit: true,
    confirmDialog: true,
  });
  // 通知の設定（Phase 22 作業 2。D-239）。設定の画面に使う。知らせるかは Rust 側が読み直して決める
  const [notifySettings, setNotifySettings] = useState<NotifySettings>(DEFAULT_NOTIFY_SETTINGS);
  // Discord の設定（D-303）。設定の画面と、アクティビティバーのアイコンに使う
  const [discordSettings, setDiscordSettings] = useState<DiscordSettings>(DEFAULT_DISCORD_SETTINGS);
  // AtCoder Problems の設定（Phase 24。D-241）。過去問の表に ID を渡すのと、設定の画面に使う
  const [atcoderProblemsSettings, setAtcoderProblemsSettings] = useState<AtcoderProblemsSettings>(
    DEFAULT_ATCODER_PROBLEMS_SETTINGS,
  );
  // 自力 AC・解説 AC の記録（Phase 33。D-257）。問題文の欄と過去問の表の両方に渡し、変えたらどちらもすぐ出し直す
  const [marks, setMarks] = useState<ProblemMarks>({});
  const [marksReady, setMarksReady] = useState(false);
  useEffect(() => {
    problemMarks()
      .then((loaded) => {
        setMarks(loaded);
        setMarksReady(true);
      })
      .catch((e) => {
        // ローカル版では、読めないとメモの欄を出さないので、理由を出す（D-280）
        if (!ONLINE) {
          setError(`記録とメモを読めません：${String(e)}`);
        }
      });
  }, []);
  async function changeMark(id: string, solved: SolvedBy | null) {
    setMarks(await setProblemMark(id, solved));
  }
  // 解き直しの印（Phase 34。D-258）
  async function changeRetry(id: string, on: boolean) {
    setMarks(await setProblemRetry(id, on));
  }
  // 問題ごとのメモ（Phase 39。D-263）
  async function changeMemo(id: string, memo: string) {
    setMarks(await setProblemMemo(id, memo));
  }
  // 「白紙から解き直す」「生成器と愚直解を作る」を押せない理由（D-258・D-259）。押せるのは、問題文の欄の問題が、
  // 実行の対象のパッケージのフォルダから決まった問題と同じとき（過去問の表などから同じ問題を出して、結び付きを外していても同じなら押せる）
  function restartBlocked(): string | undefined {
    const same =
      folderProblem !== null &&
      currentProblem !== null &&
      folderProblem.contest === currentProblem.contest &&
      folderProblem.task === currentProblem.task;
    if (!target || !same) {
      return "この問題のフォルダ（例：abc480/abc480_a）のファイルを開いてから押してください";
    }
    return undefined;
  }
  // 白紙から解き直す（D-258）：確認のダイアログ → 保存していない変更を書く → main を old/ に移して雛形で書き直す →
  // 開いているタブとファイル一覧を読み直す。知らせる文を返す（やめたら null）
  async function restartProblem(id: ProblemId): Promise<string | null> {
    if (!target || restartBlocked() !== undefined) {
      return null;
    }
    if (!(await askRestartPackage(target))) {
      return null;
    }
    if (!(await tabs.saveAll())) {
      return "保存できないファイルがあるので、白紙から解き直すのをやめました";
    }
    const result = await restartPackage(target, id);
    if (tabs.tabs.some((tab) => tab.path === result.main)) {
      await tabs.reload(result.main);
    }
    setTreeRefreshKey((key) => key + 1);
    return `${result.main} を ${result.old} に移し、雛形で書き直しました${result.input ? `。${result.input}` : ""}`;
  }
  // 生成器と愚直解を作る（D-259）。ないものだけを書き、ファイル一覧を読み直す。知らせる文を返す
  async function makeRandomPrograms(id: ProblemId): Promise<string> {
    if (!target || restartBlocked() !== undefined) {
      return restartBlocked() ?? "";
    }
    const result = await createRandomPrograms(target, id);
    if (result.created.length > 0) {
      setTreeRefreshKey((key) => key + 1);
    }
    const parts: string[] = [];
    if (result.created.length > 0) {
      parts.push(`${result.created.join("、")} を作りました`);
    }
    if (result.existed.length > 0) {
      parts.push(`${result.existed.join("、")} はすでにあるので、変えていません`);
    }
    if (result.note) {
      parts.push(result.note);
    }
    return parts.join("。");
  }
  // 順位表の設定（追跡するユーザー。Phase 31。D-253）。設定の画面に使う。表を作るときは Rust 側が読み直す
  const [standingsSettings, setStandingsSettings] = useState<StandingsSettings>(DEFAULT_STANDINGS_SETTINGS);
  // 右下パネルのタブ（Phase 31。D-253）と、「追跡」のコンテストごとの表（保存しない）
  const [bottomRightTab, setBottomRightTab] = useState<BottomRightTab>("submissions");
  const [followEntries, setFollowEntries] = useState<Record<string, FollowEntry>>({});
  const [followLoading, setFollowLoading] = useState(false);
  // 問題文の欄の設定（Phase 15 作業 3。D-196・D-197）
  const [problemSettings, setProblemSettings] = useState<ProblemSettings>(DEFAULT_PROBLEM_SETTINGS);
  // Python の設定（Phase 19 作業 3。D-221）。設定の画面に使う。動かすときは Rust 側が読み直す
  const [pythonSettings, setPythonSettings] = useState<PythonSettings>(DEFAULT_PYTHON_SETTINGS);
  // ⌘S で .py を ruff で整形するか（Phase 41。D-265）を、エディタの整形に伝える
  useEffect(() => {
    setPythonFormatOnSave(pythonSettings.formatOnSave);
  }, [pythonSettings.formatOnSave]);
  const [settingsOpen, setSettingsOpen] = useState(false);
  // 問題文の欄のタブ（D-304）。「ブラウザ」は、初めて選んだときに作り、あとは残す
  const [problemTab, setProblemTab] = useState<"problem" | "browser">("problem");
  const [browserOpened, setBrowserOpened] = useState(false);
  // 「ブラウザ」で開いてほしいページ（「解説」。D-306）。押すたびに新しいものにする
  const [browserRequest, setBrowserRequest] = useState<BrowserRequest | null>(null);
  const [settingsSeq, setSettingsSeq] = useState(0);
  const settingsOpenRef = useRef(false);
  settingsOpenRef.current = settingsOpen;
  // ファイルの作成・名前の変更・削除の後に、一覧を読み直すきっかけ（作業 4c）
  const [treeRefreshKey, setTreeRefreshKey] = useState(0);
  const showError = useCallback((message: string) => setError(message), []);
  // アプリのフォルダのファイル（settings.json・言語のスニペットのファイル）のタブを保存したら、すぐ読み直して使う（D-247）。
  // 書き方が崩れていれば、今までの外のエディタで書いたときと同じく、今の設定のまま知らせる
  const tabs = useTabs(showError, (path) => {
    if (!isAppKey(path)) {
      return;
    }
    if (appName(path) === SETTINGS_JSON) {
      void reloadSettingsOnFocus();
    } else {
      void reloadSnippetsFile(false);
    }
  });
  const activeTab = tabs.tabs.find((tab) => tab.path === tabs.activePath) ?? null;

  // 行ごとの実行回数（kp。Phase 53。D-290）。測ったときの文書のままのタブにだけ出し、編集したら消す
  const [heat, setHeat] = useState<{ path: string; doc: Text; profiled: Profiled } | null>(null);
  const heatShown =
    heat !== null && tabs.activePath === heat.path && tabs.stateOf(heat.path)?.doc.eq(heat.doc) ? heat.profiled : null;
  function updateTab(key: string, state: EditorState, docChanged: boolean) {
    tabs.update(key, state, docChanged);
    if (docChanged) {
      setHeat((current) => (current?.path === key ? null : current));
    }
  }

  // 実行の状態（D-013）
  const [runState, setRunState] = useState<RunState>("idle");
  // 下部パネル（作業 4）
  const [panelTab, setPanelTab] = useState<PanelTab>("log");
  const [runLog, setRunLog] = useState<LogEntry[] | null>(null);
  const [diagnostics, setDiagnostics] = useState<Diagnostic[] | null>(null);
  const [testState, setTestState] = useState<TestState | null>(null);
  // 最後に実行した対象。エラー一覧・実行ログの場所は、この対象のパッケージから探す（Phase 4a 作業 1）
  const [runTarget, setRunTarget] = useState<Target | null>(null);
  // サンプルテストの結果を出した対象。「このケースだけ実行」などは、今開いているファイルではなく、この対象で行う
  // （Phase 4a 作業 2。D-137）
  const [testTarget, setTestTarget] = useState<Target | null>(null);
  // 「出力を期待出力として保存」の結果の知らせ（テスト結果の上に出す。次の実行で消す）
  const [testNotice, setTestNotice] = useState<string | null>(null);
  // 今の作業領域の実行履歴（新しい順。Phase 4a 作業 4。D-137）。作業領域を開いていなければ null
  const [history, setHistory] = useState<HistoryEntry[] | null>(null);
  // エラー一覧・実行ログの場所へ移る要求（Editor に渡す）
  const [reveal, setReveal] = useState<Reveal | null>(null);
  const revealSeq = useRef(0);
  // デバッグコンソール（Phase 5 作業 3。D-146 2.8）。null ならまだデバッグしていない
  const [consoleEntries, setConsoleEntries] = useState<ConsoleEntry[] | null>(null);
  const addConsole = useCallback(
    (kind: ConsoleKind, text: string) =>
      setConsoleEntries((entries) => appendConsole(entries ?? [], kind, text)),
    [],
  );
  // デバッグ（Phase 5 作業 2・3。D-146）。止まったフレームの場所をエディタに出し、panic・操作の失敗はデバッグコンソールに出す
  const debug = useDebug({
    onOpenFrame: (frame) => void openFrame(frame),
    onLog: (text) => addConsole("info", text),
  });
  // ブレークポイントの一覧（サイドバーの「実行とデバッグ」に出す。D-182）
  const [breakpointList, setBreakpointList] = useState(allBreakpoints);
  useEffect(() => subscribeBreakpoints(() => setBreakpointList(allBreakpoints())), []);
  // 言語サーバー（rust-analyzer・clangd・basedpyright）の状態（D-130・D-210・D-225）。状態の変化と、実行ログに足す行は editor/lsp.ts から届く
  const [lspStatus, setLspStatus] = useState<LspStatus>("none");
  const [lspServer, setLspServer] = useState("rust-analyzer");
  useEffect(
    () =>
      subscribeLsp((event) => {
        if (event.kind === "status") {
          setLspStatus(event.status);
          setLspServer(event.server);
        } else {
          setRunLog((log) => appendLog(log ?? [], "lsp", event.text));
        }
      }),
    [],
  );
  // 実行の対象（D-088）。開いているファイルから決まらなければ、直前の対象を使い続ける（D-088 の 3）
  const [target, setTarget] = useState<Target | null>(null);
  // 実行の対象になると分かったファイル（1 行目の上の行を出す。D-292）。タブを行き来したときに、調べ直すのを待たずに出す
  const [targetFiles, setTargetFiles] = useState<ReadonlySet<string>>(new Set());
  // 問題（D-117・D-155）：パッケージのフォルダから決まればそれ、決まらなければ選択欄で選んだもの
  const [folderProblem, setFolderProblem] = useState<ProblemId | null>(null);
  const [chosenProblem, setChosenProblem] = useState<ProblemId | null>(null);
  // フォルダから決まった問題との紐付けを外している間（D-178）。外している間に選んだ問題は、パッケージに覚えない。
  // 対象のパッケージが変わる・作業領域を開き直すと、フォルダの問題に戻る（覚えておかない）
  const [unlinked, setUnlinked] = useState(false);
  const [unlinkedProblem, setUnlinkedProblem] = useState<ProblemId | null>(null);
  const currentProblem =
    folderProblem !== null && unlinked ? (unlinkedProblem ?? folderProblem) : (folderProblem ?? chosenProblem);
  // ツールバーの残り時間のコンテスト（D-238）：今の問題のコンテスト。選択欄で「一覧」を押したときは、
  // 一覧が読めなくても（開始前でも）そのコンテストにする。問題が変わったら、その問題のコンテストに戻る
  const [clockContest, setClockContest] = useState<string | null>(null);
  // 「コンテストを作る」で予約したコンテスト（Phase 43。D-267）。予約している間は、残り時間をこのコンテストにする
  const [reservation, setReservation] = useState<{ contest: string; token: number } | null>(null);
  const reservedContest = reservation?.contest ?? null;
  // バーチャル参加（Phase 44。D-268）。読めるまでは null
  const [virtualFile, setVirtualFile] = useState<VirtualFile | null>(null);
  useEffect(() => {
    if (!ONLINE) {
      return;
    }
    virtualState()
      .then(setVirtualFile)
      .catch((e) => showError(`バーチャル参加を読めません：${String(e)}`));
  }, []);
  useEffect(() => {
    if (currentProblem) {
      setClockContest(currentProblem.contest);
    }
  }, [currentProblem?.contest, currentProblem?.task]);
  // 対象のパッケージが変わったら、フォルダから決まる問題と、そのパッケージで前に選んだ問題を読む
  // （フォルダから決まれば、そちらを使う）。読み終わるまで（読めなければそのまま）、前のパッケージの問題は使わない
  useEffect(() => {
    if (!target) {
      return;
    }
    let cancelled = false;
    setFolderProblem(null);
    setChosenProblem(null);
    setUnlinked(false);
    setUnlinkedProblem(null);
    packageProblem(target.package)
      .then((id) => {
        if (!cancelled) {
          setFolderProblem(id);
        }
      })
      .catch(() => {});
    if (ONLINE) {
      problemChoice(target.package)
        .then((choice) => {
          if (!cancelled) {
            setChosenProblem(choice);
          }
        })
        .catch(() => {});
    }
    return () => {
      cancelled = true;
    };
  }, [target?.package]);

  // 選択欄で問題を選んだ。対象のパッケージがあれば、そのパッケージに覚える（D-117）。
  // 紐付けを外している間は覚えない（D-178）
  function chooseProblem(id: ProblemId) {
    if (folderProblem !== null && unlinked) {
      setUnlinkedProblem(id);
      return;
    }
    setChosenProblem(id);
    if (ONLINE && target) {
      setProblemChoice(target.package, id).catch((e) => showError(String(e)));
    }
  }
  // サイドバーの「コンテスト」で問題を押した（Phase 18 作業 4。D-218）。フォルダから決まった問題と紐付いているときは、
  // 選択欄の「紐付けを外す」と同じく、紐付けを外してその問題を出す（D-178）
  function showProblem(id: ProblemId) {
    if (currentProblem?.contest === id.contest && currentProblem.task === id.task) {
      return;
    }
    if (folderProblem !== null && !unlinked) {
      setUnlinked(true);
      setUnlinkedProblem(id);
      return;
    }
    chooseProblem(id);
  }
  // サイドバーの「コンテスト」で問題を押した。その問題のフォルダ（<コンテスト>/<問題 ID>/）に
  // src/main.rs・main.cpp・main.py・main.kp があれば、それを開く（開けば、問題はフォルダから決まる。D-117）。
  // なければ（作業領域を開いていないときも）、問題文の欄でその問題を選ぶ。
  // others は、同じ問題が入っているほかのコンテスト（ABC と ARC の共通の問題など）。id のフォルダになければ、そちらも探す
  async function openContestTask(chosen: ProblemId, others: string[] = []) {
    const contests = [chosen.contest, ...others.filter((contest) => contest !== chosen.contest)];
    const files = ["src/main.rs", "main.cpp", "main.py", "main.kp"];
    const candidates = contests.flatMap((contest) => files.map((file) => `${contest}/${chosen.task}/${file}`));
    const stamps = await fileStamps(candidates).catch(() => null);
    const index = stamps?.findIndex((stamp) => stamp !== null) ?? -1;
    const id = index >= 0 ? { ...chosen, contest: contests[Math.floor(index / files.length)] } : chosen;
    if (index >= 0) {
      // 紐付けを外して別の問題を出している間に、今の対象のフォルダの問題を押したときは、フォルダの問題に戻す
      // （対象のパッケージが変わらないので、ファイルを開くだけでは戻らない）。対象が変わるときは、変わったときに戻る。
      // ローカル版には選択欄がないので、いつでも戻す（D-280）
      if (!ONLINE || (folderProblem?.contest === id.contest && folderProblem.task === id.task)) {
        setUnlinked(false);
        setUnlinkedProblem(null);
      }
      if (untrusted) {
        // 信頼していないフォルダでは、開いたファイルから問題を決めない（D-128）ので、ここで選ぶ
        setChosenProblem(id);
      }
      await handleOpenFile(candidates[index]);
      return;
    }
    showProblem(id);
  }
  const buttons = runButtons(runState, target !== null, !untrusted);

  // 提出（Phase 6 作業 3。D-148）。ログインの状態、このアプリで出した提出、送らなかったときの知らせ
  const [session, setSession] = useState<SessionView | null>(null);
  const [submissions, setSubmissions] = useState<SubmissionView[]>([]);
  // サイドバーの「コンテスト」の提出状況で AC と分かった問題（Phase 42。D-266。経過時間を止める）。アプリを開いている間だけ
  // 提出状況で分かった、問題ごとのいちばん新しい AC の時刻（UNIX 時間の秒。時刻が分からなければ 0）。経過時間を止める（D-266。B-1）
  const [acceptedFromStatus, setAcceptedFromStatus] = useState<ReadonlyMap<string, number>>(new Map());
  function noteStatus(status: ContestStatus) {
    const tasks = status.tasks.filter((task) => task.accepted);
    setAcceptedFromStatus((current) => {
      if (tasks.every((task) => (current.get(task.task) ?? -1) >= (task.lastAcceptedAt ?? 0))) {
        return current;
      }
      const next = new Map(current);
      for (const task of tasks) {
        next.set(task.task, Math.max(next.get(task.task) ?? 0, task.lastAcceptedAt ?? 0));
      }
      return next;
    });
  }
  // 問題のいちばん新しい AC の時刻（提出状況と、IDE から出した提出の判定）。AC がなければ null
  function acceptedAtOf(task: string): number | null {
    const times = submissions
      .filter((submission) => submission.task === task && submission.state === "done" && submission.judge?.label === "AC")
      .map((submission) => Math.floor(submission.timeMs / 1000));
    const fromStatus = acceptedFromStatus.get(task);
    if (fromStatus !== undefined) {
      times.push(fromStatus);
    }
    return times.length > 0 ? Math.max(...times) : null;
  }
  const [submitNotice, setSubmitNotice] = useState<SubmitNotice | null>(null);
  const [copyNote, setCopyNote] = useState<string | null>(null);
  // 提出を送っている間（フォームの読み取り・確認のダイアログ・送信）。押した直後に同期的に立てる
  const [sending, setSending] = useState(false);
  const sendingRef = useRef(false);
  // デバッグで止まって選んでいるフレームの行（エディタで強調する。D-146 2.6）
  const selectedFrame =
    debug.view.phase === "stopped"
      ? debug.view.frames.find((frame) => frame.id === debug.view.selectedFrameId)
      : undefined;
  const stoppedKey = selectedFrame ? (selectedFrame.workspacePath ?? selectedFrame.sourceUri) : null;
  const stoppedLine: StoppedLine | null =
    selectedFrame && stoppedKey ? { key: stoppedKey, line: selectedFrame.line } : null;
  // 状態の文字（D-130）。信頼していないフォルダでは言語サーバーを動かさないので、その理由を出す（D-128）
  const lspLabel: { text: string; failed: boolean } | null = untrusted
    ? { text: "言語サーバー：停止（フォルダを信頼していません）", failed: false }
    : lspStatus === "none"
      ? null
      : {
          text: `${lspServer}：${LSP_STATUS_TEXT[lspStatus]}`,
          failed: lspStatus === "failed",
        };
  // C++・Python はパッケージのフォルダの名前に「（C++）」「（Python）」を添える（ルートのパッケージなら main.cpp・main.py。
  // D-204・D-220）
  const targetLabel = target
    ? target.language === "cpp"
      ? `${target.package.split("/").pop() || "main.cpp"}（C++）`
      : target.language === "python"
        ? `${target.package.split("/").pop() || "main.py"}（Python）`
      : target.language === "kp"
        ? `${target.package.split("/").pop() || "main.kp"}（kp）`
      : target.package === "" || target.package.split("/").pop() === target.bin
        ? target.bin
        : `${target.package} の ${target.bin}`
    : null;
  useEffect(() => {
    const path = tabs.activePath;
    // 信頼していないフォルダでは、cargo を動かして対象を決めない（D-128）。
    // 読み取り専用のタブ（作業領域の外のソース）・アプリのフォルダのファイルのタブ（D-247）からは決めない（直前の対象を使い続ける）
    if (!path || untrusted || isReadOnlyKey(path) || isAppKey(path)) {
      return;
    }
    let cancelled = false;
    resolveTarget(path)
      .then((resolved) => {
        if (!cancelled && resolved) {
          setTarget(resolved);
          // テストケース（test/）・生成器など（examples/）は、対象は決まるが、解答のコードではない
          const inside = resolved.package === "" ? path : path.slice(resolved.package.length + 1);
          if (!/^(test|examples)\//.test(inside)) {
            setTargetFiles((current) => (current.has(path) ? current : new Set(current).add(path)));
          }
        }
      })
      // 決められないとき（cargo が見つからない、Cargo.toml が壊れているなど）は理由を表示し、
      // 直前の対象を使い続ける
      .catch((e) => {
        if (!cancelled) {
          showError(String(e));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [tabs.activePath, untrusted, showError]);

  // 実行を始めてから終わるまで true。押した直後に同期的に立てる（二重に押しても 2 つ始めないように）
  const runningRef = useRef(false);
  // 保存している間に「停止」が押されたら true（保存の後に始めない）
  const stopRequestedRef = useRef(false);
  // 今の実行。ended は終わったら解決する。inspecting は、判定を出し終えて検査している間（kp。D-295）。
  // interrupted は、検査の途中で別の操作を始めたので止めたか（D-307）
  const currentRunRef = useRef<{
    target: Target;
    inspecting: boolean;
    interrupted: boolean;
    cases: CaseResult[];
    ended: Promise<void>;
  } | null>(null);

  // 検査を止めて、終わるのを待つ（D-307）。続けて次の操作を始めてよければ、止めた実行を返す。
  // 検査の間でない・ほかの操作がもう待っているときは null
  async function interruptInspection() {
    const run = currentRunRef.current;
    if (run === null || !run.inspecting || run.interrupted) {
      return null;
    }
    run.interrupted = true;
    // 停止の命令が、次に始めるものに届かないように、両方を待つ
    await Promise.all([stopRun().catch(() => {}), run.ended]);
    return runningRef.current ? null : run;
  }

  // 「実行」「サンプルテスト」「ランダムテスト」「対話テスト」「デバッグ」ボタン（kind がどれか）。
  // 実行中は、押したボタンが「停止」なので、止める（D-009・D-013）。
  // cases を渡すと、その名前（`sample-N`・`random-N`）のケースだけをテストし直す（結果の一部を入れ替える。Phase 4a 作業 2。D-137）。
  // ランダムテスト（Phase 4b 作業 3。D-143）は、結果を「テスト結果」のタブに出す。
  // check（kp。Phase 54。D-294）は、サンプルテストと同じケースを、実行時の検査付きで動かす。
  // デバッグ（Phase 5 作業 2。D-146）は、dev でビルドして lldb-dap で動かす。出力と経過は実行ログに出す
  // profile（kp の行ごとの実行回数。Phase 53。D-290）は、profileInput の入力で測り、結果を main.kp のエディタに出す。
  // trace（watch の変数の移り変わり。D-291）も、profileInput の入力で動かし、結果を中央の「移り変わり」のタブに出す。
  // debugCase は、デバッグの標準入力にするケース（テスト結果の「このケースをデバッグ」。D-146 2.4）。
  // 検査の途中で別の操作を始めたので止まったときだけ true を返す（D-307）
  async function handleStart(
    kind: "run" | "test" | "check" | "random" | "interactive" | "complexity" | "profile" | "trace" | "debug",
    cases?: string[],
    debugCase?: string,
    profileInput: ProfileInput = { kind: "file" },
  ): Promise<boolean> {
    const test =
      kind === "test" || kind === "check" || kind === "random" || kind === "interactive" || kind === "complexity";
    if (runningRef.current && !currentRunRef.current?.inspecting) {
      stopRequestedRef.current = true;
      void stopRun();
      return false;
    }
    // 一部のケースの再実行と、ケースを選んだデバッグは、その結果を出した対象で行う
    const runOn = cases || debugCase || profileInput.kind === "case" ? testTarget : target;
    if (!runOn || (cases && kind !== "test" && kind !== "check" && kind !== "interactive")) {
      return false;
    }
    // 検査の間なら、検査を止めてから始める（D-307）
    let before = testState?.cases ?? [];
    if (runningRef.current) {
      const stopped = await interruptInspection();
      if (stopped === null) {
        return false;
      }
      before = stopped.cases;
    } else if (runState !== "idle" && runState !== "inspecting") {
      // runState は押したときのもの。検査を止めたあとに続けて呼ばれたときは、"inspecting" のまま残っている
      return false;
    }
    // 結果のケースの一覧（一部のケースの再実行では、前の結果に入れ替えていく）
    let merged = cases ? before : [];
    runningRef.current = true;
    stopRequestedRef.current = false;
    setRunState(
      kind === "run"
        ? "running"
        : kind === "test"
          ? "testing"
          : kind === "check"
            ? "checking"
            : kind === "random"
              ? "randomTesting"
              : kind === "interactive"
                ? "interactiveTesting"
                : kind === "complexity"
                  ? "measuring"
                  : kind === "profile"
                    ? "profiling"
                    : kind === "trace"
                      ? "tracing"
                      : "debugging",
    );
    // 未保存のタブを保存してから始める（D-089）。保存できないか、その間に止められたら始めない
    if (!(await tabs.saveAll()) || stopRequestedRef.current) {
      runningRef.current = false;
      setRunState("idle");
      return false;
    }
    // 実行回数は main.kp の行に出すので、開いて手前に出し、測るときの文書を覚えておく
    const profilePath = runOn.package === "" ? "main.kp" : `${runOn.package}/main.kp`;
    let profileDoc: Text | null = null;
    if (kind === "profile" || kind === "trace") {
      if (kind === "profile") {
        setHeat(null);
      }
      await handleOpenFile(profilePath);
      profileDoc = tabs.stateOf(profilePath)?.doc ?? null;
      if (profileDoc === null || stopRequestedRef.current) {
        runningRef.current = false;
        setRunState("idle");
        return false;
      }
      // watch がどこにもなければ、ビルドせずに書き方を案内する
      if (kind === "trace" && !/\bwatch[ \t]+[A-Za-z_]/.test(profileDoc.toString())) {
        showTrace(profilePath, profileDoc, null);
        runningRef.current = false;
        setRunState("idle");
        return false;
      }
    }
    setRunLog([]);
    setDiagnostics(null);
    setTestNotice(null);
    setRunTarget(runOn);
    if (kind === "debug") {
      debug.begin();
      setConsoleEntries([]);
      // サイドバーを「実行とデバッグ」にする（止まったところの変数を見られるように。D-182）
      setSidebarView("debug");
      setSidebar((current) => ({ ...current, visible: true }));
    }
    if (test) {
      setTestTarget(runOn);
      // 一部のケースだけなら、ほかのケースの結果は残す
      setTestState((state) => ({
        cases: cases && state ? state.cases : [],
        running: null,
        summary: null,
        mode:
          kind === "random"
            ? "random"
            : kind === "interactive"
              ? "interactive"
              : kind === "complexity"
                ? "complexity"
                : "sample",
        progress: null,
        shrinking: null,
        inspecting: null,
        complexity: kind === "complexity" ? { steps: [], result: null } : undefined,
      }));
    }
    // デバッグを始めると、デバッグコンソールを前に出す（D-146 2.8）
    setPanelTab(test ? "results" : kind === "debug" ? "debugConsole" : "log");
    setBottomPanel((current) => ({ ...current, visible: true }));
    let end = () => {};
    const ended = new Promise<void>((resolve) => {
      end = resolve;
    });
    const run = { target: runOn, inspecting: false, interrupted: false, cases: merged, ended };
    currentRunRef.current = run;
    const onEvent = (event: RunEvent) => {
      // 次の実行が始まったあとに届いた、前の実行の知らせは使わない
      if (currentRunRef.current !== run) {
        return;
      }
      if (event.type === "log") {
        setRunLog((log) => appendLog(log ?? [], event.kind, event.text));
      } else if (event.type === "diagnostics") {
        setDiagnostics(event.items);
      } else if (event.type === "caseStarted") {
        setTestState((state) => state && { ...state, running: event.name });
      } else if (event.type === "inspecting") {
        const inspecting = { name: event.name };
        if (runningRef.current) {
          run.inspecting = true;
          setRunState("inspecting");
        }
        setTestState((state) => state && { ...state, running: null, inspecting });
      } else if (event.type === "complexityStep") {
        const step = event.step;
        setTestState(
          (state) =>
            state && {
              ...state,
              complexity: { steps: [...(state.complexity?.steps ?? []), step], result: null },
            },
        );
      } else if (event.type === "randomProgress") {
        const progress = { index: event.index, total: event.total, seed: event.seed };
        setTestState((state) => state && { ...state, progress });
      } else if (event.type === "randomShrinking") {
        const shrinking = { seed: event.seed, firstWords: event.firstWords, words: event.words };
        setTestState((state) => state && { ...state, progress: null, shrinking });
      } else if (event.type === "debug") {
        debug.onEvent(event.event);
        // プログラムの出力（標準出力と標準エラーは混ざって届く）と終わり方は、デバッグコンソールに出す（D-146 2.8）
        const notice = event.event;
        if (notice.kind === "output") {
          addConsole(consoleKindOf(notice.category), notice.text);
        } else if (notice.kind === "exited") {
          const code = notice.code === null ? "不明" : String(notice.code);
          addConsole("info", `\nプログラムが終わりました（終了コード ${code}）\n`);
        }
      } else if (event.type === "case") {
        merged = mergeCase(merged, event.result);
        run.cases = merged;
        const next = merged;
        setTestState((state) => state && { ...state, running: null, cases: next });
      } else {
        // 一部のケースだけ実行したときは、実行した件数ではなく、全ケースの結果から数え直す
        const finish = event.finish;
        const summary = describeFinish(
          cases && finish.kind === "tested"
            ? summarizeCases(merged)
            : cases && finish.kind === "interactiveTested"
              ? summarizeInteractive(merged)
              : finish,
          testTitle(merged),
        );
        setRunLog((log) => appendLog(log ?? [], "info", `\n${summary}\n`));
        if (finish.kind === "traced" && profileDoc !== null) {
          showTrace(profilePath, profileDoc, finish);
        }
        if (finish.kind === "profiled" && profileDoc !== null) {
          // 測っている間に編集されていたら、行がずれるので出さない
          if (tabs.stateOf(profilePath)?.doc.eq(profileDoc)) {
            setHeat({ path: profilePath, doc: profileDoc, profiled: finish });
          } else {
            setRunLog((log) =>
              appendLog(log ?? [], "info", "測っている間に main.kp が変わったので、エディタには出しません。もう一度測ってください\n"),
            );
          }
        }
        if (test) {
          const compileError = finish.kind === "compileError";
          setTestState(
            (state) =>
              state && {
                ...state,
                running: null,
                inspecting: null,
                progress: null,
                shrinking: null,
                summary,
                compileError,
                complexity:
                  finish.kind === "measured"
                    ? { steps: finish.steps, result: finish }
                    : state.complexity,
              },
          );
        }
        if (event.finish.kind === "compileError") {
          setPanelTab("errors");
        } else if (event.finish.kind === "failed" || event.finish.kind === "buildStopped") {
          // テストケースがない、ビルドに失敗したなどの理由は実行ログにある
          setPanelTab("log");
        }
      }
    };
    try {
      if (kind === "random") {
        await startRandom(runOn, onEvent);
      } else if (kind === "complexity") {
        await startComplexity(runOn, onEvent);
      } else if (kind === "profile") {
        await startRecording(runOn, false, profileInput, onEvent);
      } else if (kind === "trace") {
        await startRecording(runOn, true, profileInput, onEvent);
      } else if (kind === "debug") {
        const breakpoints = allBreakpoints().map(({ path, entries }) => ({
          path,
          lines: entries.map((entry) => entry.line),
        }));
        await startDebug(runOn, breakpoints, onEvent, debugCase);
      } else if (kind === "interactive") {
        await startInteractive(runOn, onEvent, cases);
      } else {
        await startRun(runOn, test, onEvent, cases, kind === "check");
      }
    } catch (e) {
      setRunLog((log) => appendLog(log ?? [], "info", `\n実行できませんでした：${String(e)}\n`));
    } finally {
      runningRef.current = false;
      run.inspecting = false;
      setRunState("idle");
      if (kind === "debug") {
        debug.end();
      }
      // 失敗などで終わりのイベントが届かなかったときも、「実行中」の表示を消す
      setTestState((state) =>
        state?.progress || state?.shrinking || state?.inspecting
          ? { ...state, progress: null, shrinking: null, inspecting: null }
          : state,
      );
      // 結果は Rust 側が履歴に残したので、読み直す
      void refreshHistory();
      end();
    }
    return run.interrupted;
  }

  // 「提出結果」を出す（右列・右下パネルを閉じていれば開き、「追跡」を出していれば「提出結果」に切り替える。D-182・D-253）
  function showSubmissions() {
    setRightColumn((current) => ({ ...current, visible: true }));
    setBottomRightPanel((current) => ({ ...current, visible: true }));
    setBottomRightTab("submissions");
  }

  // 順位表を読んだ結果で、「追跡」の表を新しくする（右下の「更新」と、サイドバーの「コンテスト」の読み。D-253）
  function applyStandings(contest: string, outcome: StandingsOutcome) {
    setFollowEntries((entries) => ({
      ...entries,
      [contest]: followEntryAfter(entries[contest], outcome, Date.now()),
    }));
  }

  // 「追跡」の「更新」：順位表だけを読む
  async function refreshFollow() {
    const contest = currentProblem?.contest;
    if (!contest || followLoading) {
      return;
    }
    setFollowLoading(true);
    try {
      applyStandings(contest, await contestStandings(contest));
    } catch (e) {
      applyStandings(contest, { kind: "failed", message: String(e) });
    } finally {
      setFollowLoading(false);
    }
  }

  // 「提出」ボタン・ショートカット（D-148 §2.2〜§2.5）。未保存のタブを保存してから（D-089）、Rust 側に頼む。
  // 開催期間・ログイン・フォームを確かめ、確認のダイアログを出して送るのは Rust 側
  async function handleSubmit() {
    const runOn = target;
    const problem = currentProblem;
    if (sendingRef.current || !runOn || !problem || submitView.disabledReason !== null) {
      return;
    }
    // 検査の間なら、検査を止めて、出ている判定で進む（D-307）
    let judged = false;
    if (runningRef.current) {
      const stopped = await interruptInspection();
      if (stopped === null) {
        return;
      }
      judged = stopped.target.package === runOn.package && stopped.target.bin === runOn.bin;
    }
    // 提出の前のサンプルテスト（D-162）。テスト結果のタブに出る。通ったかは Rust 側が実行履歴で確かめ、
    // 通っていなければ送らない（ケースがなければ、テストをせずに確認のダイアログを出す）。
    // 前回のテストがすべて AC で、そのあと何も変わっていなければ省く（D-298）。
    // 検査を止めたときも省く（通っていなければ、Rust 側が "needsTest" を返す。検査で問題が見つかっていれば、確認のダイアログが出る）
    const skipped = submitSettings.testBeforeSubmit && ((await canSkipTest(runOn)) || judged);
    if (submitSettings.testBeforeSubmit && !skipped && !(await testBeforeSubmit())) {
      return;
    }
    // 省いたあと、送る直前の確かめで変わっていると分かったら（展開したヘッダーなど）、テストしてからもう一度送る
    if ((await sendSubmission(runOn, problem, skipped)) === "needsTest" && (await testBeforeSubmit())) {
      await sendSubmission(runOn, problem, false);
    }
  }

  // 前回のサンプルテストから何も変わっていないか。保存してから、Rust 側が実行履歴と更新日時で確かめる。
  // 保存・確かめに失敗したら、省かない（続くテストか提出が、理由を出す）
  async function canSkipTest(runOn: Target): Promise<boolean> {
    sendingRef.current = true;
    setSending(true);
    try {
      const passed = (await tabs.saveAll()) ? await passedSampleTest(runOn) : null;
      if (passed === null) {
        return false;
      }
      setRunLog((log) =>
        appendLog(
          log ?? [],
          "info",
          `\n前回のサンプルテスト（${passed.time}、全 ${passed.total} 件 AC）から変わっていないので、テストを省きました\n`,
        ),
      );
      return true;
    } catch {
      return false;
    } finally {
      sendingRef.current = false;
      setSending(false);
    }
  }

  // 提出の前のサンプルテストを動かす。止めた・始められなかったときは false（提出しない）
  async function testBeforeSubmit(): Promise<boolean> {
    // 確かめている間に別の処理が始まっていたら、それを止めないように（handleStart は、実行中なら停止になる）
    if (runningRef.current) {
      showSubmissions();
      setSubmitNotice({ kind: "error", message: "別の処理を実行中なので、提出しませんでした" });
      return false;
    }
    if (await handleStart("test")) {
      showSubmissions();
      setSubmitNotice({ kind: "error", message: "検査の途中で別の操作を始めたので、提出しませんでした" });
      return false;
    }
    if (stopRequestedRef.current) {
      showSubmissions();
      setSubmitNotice({ kind: "error", message: "サンプルテストを止めたので、提出しませんでした" });
      return false;
    }
    return true;
  }

  // Rust 側に提出を頼み、結果を出す。テストが要ると分かったときだけ "needsTest" を返す
  async function sendSubmission(runOn: Target, problem: ProblemId, testSkipped: boolean): Promise<"needsTest" | null> {
    sendingRef.current = true;
    setSending(true);
    setSubmitNotice(null);
    setCopyNote(null);
    showSubmissions();
    try {
      if (!(await tabs.saveAll())) {
        setSubmitNotice({ kind: "error", message: "保存できなかったファイルがあるので、送りませんでした" });
        return null;
      }
      const outcome = await atcoderSubmit(runOn, problem, testSkipped);
      if (outcome.kind === "needsTest") {
        return "needsTest";
      }
      if (outcome.kind === "sent") {
        setSubmissions((list) => upsertSubmission(list, outcome.submission));
        if (outcome.dialogSkipped !== undefined) {
          const total = outcome.dialogSkipped;
          setRunLog((log) =>
            appendLog(log ?? [], "info", `\n確認のダイアログを省いて提出しました（サンプルテスト 全 ${total} 件 AC）\n`),
          );
        }
        // Rust 側が履歴に残したので、読み直す
        void refreshHistory();
      } else {
        setSubmitNotice({ kind: "outcome", outcome, problem });
      }
    } catch (e) {
      setSubmitNotice({ kind: "error", message: String(e) });
    } finally {
      sendingRef.current = false;
      setSending(false);
    }
    return null;
  }

  // 「コードをコピーして公式の提出ページを開く」（期間の外・送らなかったとき。D-148 §2.5）。
  // 保存してから、ディスクのファイルの中身をコピーする
  async function handleCopyAndOpen(file: string, problem: { contest: string; task: string }) {
    setCopyNote(null);
    try {
      if (!(await tabs.saveAll())) {
        setCopyNote("保存できなかったファイルがあるので、コピーしませんでした");
        return;
      }
      // 提出と同じく、C++ は `#include "…"`（D-248）、Rust は `mod x;`（D-250）、Python は自作のモジュール（D-252）を展開したものをコピーする
      const { content, expanded, missing } = await copySource(file);
      const what = file.endsWith(".rs") || file.endsWith(".py") ? "モジュール" : "ヘッダー";
      if (!(await copyText(content))) {
        setCopyNote("コピーできませんでした");
        return;
      }
      await openSubmitPage(problem);
      const notes = ["コードをコピーし、提出のページをブラウザで開きました"];
      if (expanded.length > 0) {
        notes.push(`展開した${what}：${expanded.join("、")}`);
      }
      if (missing.length > 0) {
        notes.push(`展開していない${what}：${missing.join("、")}（ジャッジには、このファイルだけが置かれます）`);
      }
      setCopyNote(notes.join("。"));
    } catch (e) {
      setCopyNote(String(e));
    }
  }

  // ローカル版の「コードをコピー」（D-280）。保存してから、提出と同じく 1 つのファイルにまとめたものをクリップボードに入れ、
  // まとめたものと注意を実行ログに出す。ブラウザは開かない
  async function handleCopySource() {
    if (sendingRef.current || copyPath === null) {
      return;
    }
    const file = copyPath;
    // 検査の間なら、検査を止めてから（D-307）
    if (runningRef.current && (await interruptInspection()) === null) {
      return;
    }
    sendingRef.current = true;
    setSending(true);
    const say = (text: string) => {
      setRunLog((log) => appendLog(log ?? [], "info", `\n${text}\n`));
      setPanelTab("log");
      setBottomPanel((current) => ({ ...current, visible: true }));
    };
    try {
      if (!(await tabs.saveAll())) {
        say("保存できなかったファイルがあるので、コピーしませんでした");
        return;
      }
      const { content, expanded, missing } = await copySource(file);
      if (!(await copyText(content))) {
        say("コードをコピーできませんでした");
        return;
      }
      const what = isCppPath(file) ? "ヘッダー" : "モジュール";
      const lines = [`${file} のコードをコピーしました`];
      if (expanded.length > 0) {
        lines.push(`展開した${what}：${expanded.join("、")}`);
      }
      if (missing.length > 0) {
        lines.push(`注意：展開していない${what}：${missing.join("、")}（ジャッジには、このファイルだけが置かれます）`);
      }
      say(lines.join("\n"));
    } catch (e) {
      say(`コードをコピーできませんでした：${String(e)}`);
    } finally {
      sendingRef.current = false;
      setSending(false);
    }
  }

  // 開いている .kp を変換した C++ を、読み取り専用のタブで見せる（D-287）。もう一度押すと、今の内容で変換し直す
  async function showKpCpp(path: string) {
    setError(null);
    try {
      if (!(await tabs.save(path))) {
        return;
      }
      const { uri, location, content } = await kpCppSource(path);
      tabs.openGenerated(uri, location, content);
    } catch (e) {
      showError(String(e));
    }
  }

  async function handleLogin() {
    try {
      await atcoderLogin();
    } catch (e) {
      showError(String(e));
    }
  }

  async function handleLogout() {
    try {
      setSession(await atcoderLogout());
    } catch (e) {
      showError(String(e));
    }
  }

  async function handleRefreshSubmission(key: number) {
    try {
      const view = await refreshSubmission(key);
      setSubmissions((list) => upsertSubmission(list, view));
    } catch (e) {
      showError(String(e));
    }
  }

  function handleOpenSubmission(contest: string, submissionId: number | null) {
    if (ONLINE) {
      openSubmissionPage(contest, submissionId).catch((e) => showError(String(e)));
    }
  }

  // ログインの状態と、このアプリで出した提出（画面を読み込み直しても、Rust 側が覚えている）を読む。
  // そのあとは、Rust 側からのイベントで変える。判定が決まったら、履歴を読み直す（Rust 側が判定を書き足した）
  const refreshHistoryRef = useRef(refreshHistory);
  refreshHistoryRef.current = refreshHistory;
  useEffect(() => {
    if (!ONLINE) {
      return;
    }
    atcoderSession()
      .then(setSession)
      .catch(() => setSession({ loggedIn: false, userName: null, error: null }));
    atcoderSubmissions()
      .then((list) => setSubmissions((current) => list.reduce(upsertSubmission, current)))
      .catch(() => {});
    const stopSession = onSession(setSession);
    const stopSubmission = onSubmission((view) => {
      setSubmissions((list) => upsertSubmission(list, view));
      if (view.state === "done") {
        void refreshHistoryRef.current();
      }
    });
    return () => {
      void stopSession.then((stop) => stop());
      void stopSubmission.then((stop) => stop());
    };
  }, []);

  // 今の作業領域の実行履歴を読み直す。読めなければ、理由を表示して空にする
  async function refreshHistory() {
    try {
      setHistory(await loadHistory());
    } catch (e) {
      setHistory([]);
      showError(`実行履歴を読めません：${String(e)}`);
    }
  }

  // 「履歴を消去」。確認の画面は Rust 側で出す
  async function handleClearHistory() {
    try {
      if (await clearHistory()) {
        await refreshHistory();
      }
    } catch (e) {
      showError(String(e));
    }
  }

  // エラー一覧の項目・実行ログの場所（ファイル名:行:列）を押したとき、そのファイルをタブで開いて、場所へ移る。
  // 作業領域の外（標準ライブラリなど）や見つからないファイルは、理由を表示する（Phase 4a 作業 1。D-137）
  // from は、file の元になる対象（テスト結果では、そのテストの対象）
  async function handleOpenLocation(file: string, line: number, column: number | null, from = runTarget ?? target) {
    try {
      const path = await locateSource(from?.package ?? "", file);
      if (path === null) {
        showError(
          `作業領域の中に見つからないファイルです：${file}（作業領域の外のファイルは、ここからは開けません）`,
        );
        return;
      }
      setError(null);
      await tabs.open(path);
      if (tabs.stateOf(path) === undefined) {
        return;
      }
      revealSeq.current += 1;
      setReveal({ key: path, line, column, seq: revealSeq.current });
    } catch (e) {
      showError(String(e));
    }
  }

  // デバッグコンソールで打った式・コマンドを、選んでいるフレームで評価する（D-145 の 3・D-146 2.8）
  async function handleEvaluate(expression: string) {
    addConsole("input", expression);
    try {
      const answer = await debugEvaluate(expression, debug.view.selectedFrameId, "repl");
      addConsole("result", answer.result.endsWith("\n") ? answer.result : `${answer.result}\n`);
    } catch (e) {
      addConsole("error", `${String(e)}\n`);
    }
  }

  // デバッグで止まったフレームの場所を開く（D-146 2.6）。作業領域の中は通常のタブ、外（標準ライブラリなど）は
  // ファイルがあれば読み取り専用のタブ（D-133）。開けなければ開かない
  async function openFrame(frame: FrameView) {
    try {
      let key: string | null = null;
      if (frame.workspacePath) {
        await tabs.open(frame.workspacePath);
        key = tabs.stateOf(frame.workspacePath) ? frame.workspacePath : null;
      } else if (frame.sourceUri) {
        key = (await tabs.openReadOnly(frame.sourceUri)) === null ? frame.sourceUri : null;
      }
      if (key) {
        revealSeq.current += 1;
        setReveal({ key, line: frame.line, column: frame.column > 0 ? frame.column : null, seq: revealSeq.current });
      }
    } catch (e) {
      showError(String(e));
    }
  }

  // サイドバーの「ライブラリ」の「入れる」（Phase 46。D-271）。開いている作業領域のファイル（同じ言語）に、#include・import・use の
  // 行をエディタの変更として入れる（⌘Z で戻せる）。Rust は先に、Cargo.toml に依存がなければ確かめてから足す。結果の知らせを返す
  async function insertLibrary(library: Library, item: LibraryItem | null): Promise<string> {
    const label = library.language === "cpp" ? "C++" : library.language === "rust" ? "Rust" : "Python";
    const target = activeEditorTarget();
    const path = target?.key ?? null;
    if (
      !target ||
      !path ||
      path !== tabs.activePath ||
      isReadOnlyKey(path) ||
      isAppKey(path) ||
      editorLanguageOf(path) !== library.language
    ) {
      return `入れる先の ${label} のファイル（作業領域の中のもの）をエディタで開いてから押してください`;
    }
    const line = item?.insert ?? library.insert;
    let added: string | null = null;
    if (library.language === "rust" && library.crate) {
      // 開いている Cargo.toml に保存していない変更があれば、先に保存する（Rust 側が書くファイルと食い違わないように）
      const dirtyManifest = tabs.tabs.find(
        (tab) => tab.dirty && tab.path.endsWith("Cargo.toml") && path.startsWith(tab.path.slice(0, -"Cargo.toml".length)),
      );
      if (dirtyManifest && !(await tabs.save(dirtyManifest.path))) {
        return `${dirtyManifest.path} を保存できないので、入れませんでした`;
      }
      const result = await addLibraryDependency(path, library.crate);
      if (result.status === "cancelled") {
        return "入れるのをやめました";
      }
      if (result.status === "added") {
        added = result.manifest;
        if (tabs.stateOf(result.manifest)) {
          await tabs.reload(result.manifest);
        }
        // rust-analyzer に、新しい依存を読ませる
        restartRustAnalyzer();
      }
    }
    // 確かめの窓の間にタブが変わっていれば入れない
    const now = activeEditorTarget();
    if (!now || now.key !== path) {
      return `${added ? `${added} に依存を足しました。` : ""}入れる先のファイルが変わったので、「${line}」は入れませんでした`;
    }
    const text = now.view.state.doc.toString();
    const plan = await planLibraryInsert(library.language, text, line);
    const view = activeEditorTarget()?.view;
    if (!view || view !== now.view || view.state.doc.toString() !== text) {
      return "入れる間にファイルが変わったので、入れませんでした。もう一度押してください";
    }
    if (plan.already) {
      return `${added ? `${added} に依存を足しました。` : ""}「${line}」はもう入っています`;
    }
    const doc = view.state.doc;
    const change =
      plan.line < doc.lines
        ? { from: doc.line(plan.line + 1).from, insert: `${line}\n` }
        : { from: doc.length, insert: `\n${line}` };
    view.dispatch({ changes: change, scrollIntoView: true, userEvent: "input" });
    view.focus();
    return `${added ? `${added} に依存を足しました。` : ""}「${line}」を ${plan.line + 1} 行目に入れました（⌘Z で戻せます）`;
  }

  // サイドバーの「ライブラリ」の「開く」・中の名前（Phase 46。D-271）。自作のライブラリはアプリのフォルダのタブ（書ける。D-247 と同じ）、
  // AC Library は読み取り専用のタブ（D-210）。中の名前なら、その行へ移る。開けなければ理由を返す
  async function openLibrary(library: Library, item: LibraryItem | null): Promise<string | null> {
    setError(null);
    setExtraActive(null);
    let key: string;
    if (library.uri) {
      const reason = await tabs.openReadOnly(library.uri);
      if (reason !== null) {
        return reason;
      }
      key = library.uri;
    } else {
      key = appKey(item?.path ?? library.path);
      await tabs.open(key);
      if (!tabs.stateOf(key)) {
        return null;
      }
    }
    if (item) {
      revealSeq.current += 1;
      setReveal({ key, line: item.line, column: null, seq: revealSeq.current });
    }
    return null;
  }

  // ブレークポイントの一覧で押した行を開く
  async function openBreakpoint(path: string, line: number) {
    setError(null);
    await tabs.open(path);
    if (tabs.stateOf(path)) {
      revealSeq.current += 1;
      setReveal({ key: path, line, column: null, seq: revealSeq.current });
    }
  }

  // テスト結果のケースの実際の出力を、期待出力（sample-N.out）として保存する（Phase 4a 作業 3。D-137）。
  // 保存先は、そのテスト結果を出した対象のパッケージの中。上書きの確認は Rust 側で出す
  async function handleSaveExpected(result: CaseResult) {
    if (!testTarget) {
      return;
    }
    const folder = testTarget.package;
    const path = folder === "" ? result.outFile : `${folder}/${result.outFile}`;
    const name = result.outFile.slice(result.outFile.lastIndexOf("/") + 1);
    try {
      const saved = await saveExpected(path, result.actual);
      setTestNotice(
        saved === "cancelled"
          ? `${name} の上書きをキャンセルしました`
          : saved === "unchanged"
            ? `${name} はすでに同じ内容です`
            : `${name} に保存しました。サンプルテストを実行すると反映されます`,
      );
      if (saved === "written") {
        setTreeRefreshKey((key) => key + 1);
      }
    } catch (e) {
      showError(String(e));
    }
  }

  // 「テストケースを足す」（Phase 25 作業 1。D-243）。実行の対象のテストケースのフォルダに sample-N として足す
  async function handleAddCase(input: string, expected: string): Promise<boolean> {
    if (!target) {
      return false;
    }
    try {
      const added = await addTestCase(target, input, expected);
      const where = added.folder ? `${added.folder}/` : "";
      setTestNotice(
        `${where}${added.name}.in${expected.trim() === "" ? "" : ` と ${added.name}.out`} を足しました。サンプルテストを実行すると使われます`,
      );
      setTreeRefreshKey((key) => key + 1);
      return true;
    } catch (e) {
      setTestNotice(`テストケースを足せませんでした：${String(e)}`);
      return false;
    }
  }

  // 信頼し直す（確認の画面は Rust 側。D-172）
  async function handleTrust() {
    try {
      if (await trustWorkspace()) {
        setTrusted(true);
      }
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleOpenWorkspace() {
    // 実行・テスト・デバッグ・提出の間は開き直さない（Rust 側でも、問題を作っている間を含めて断る。D-166）
    if (runningRef.current || sendingRef.current) {
      setError(`実行・テスト・デバッグ${ONLINE ? "・提出" : ""}の間は、別のフォルダを開けません`);
      return;
    }
    // 別のフォルダを開くとタブをすべて閉じる。未保存のタブは先に保存し、保存できなければ、
    // 変更を捨てるかを聞く（捨てないなら開き直さない。D-164）
    const failed = await tabs.saveAllReporting();
    if (failed.length > 0 && !(await askDiscardChanges(failed, "folder"))) {
      return;
    }
    try {
      const opened = await openWorkspace();
      if (opened !== null) {
        if (!(await tabs.closeAll(failed.length > 0))) {
          return;
        }
        setWorkspaceName(opened.name);
        setWorkspaceSeq((seq) => seq + 1);
        setTrusted(opened.trusted);
        void refreshHistory();
        // 別のフォルダでは、前のフォルダの対象・テスト結果・エラー一覧・問題・ブレークポイントを使わない
        // （「このケースだけ実行」などが、新しいフォルダの同じ相対パスに対して動かないように。D-166）
        setTarget(null);
        setTargetFiles(new Set());
        setRunTarget(null);
        setTestState(null);
        setTestTarget(null);
        setDiagnostics(null);
        setHeat(null);
        setTrace(null);
        closeExtra("trace");
        setFolderProblem(null);
        setChosenProblem(null);
        setUnlinked(false);
        setUnlinkedProblem(null);
        clearAllBreakpoints();
        setError(null);
      }
    } catch (e) {
      setError(String(e));
    }
  }

  // 起動したときに、保存してあったレイアウト・キー割り当て・前回の作業領域とタブを戻す（作業 6）
  const [restored, setRestored] = useState(false);
  // 中央のファイルでないタブ（Phase 24 の「過去問」〔D-242〕・Phase 26 の「設定」〔D-246〕）。ファイルのタブとは別に持つ
  // （保存・LSP などの対象にしない）。手前にあるときは、エディタを隠して（消さずに）中身を出す
  const [extraOpen, setExtraOpen] = useState<ExtraKind[]>([]);
  const [extraActive, setExtraActive] = useState<ExtraKind | null>(null);
  // state.json から読んだもの（起動のときの読み戻しに使う）
  const savedExtraRef = useRef<Record<ExtraKind, string>>({
    past: "closed",
    settings: "closed",
    graph: "closed",
    trace: "closed",
  });
  // 「過去問」の「JOI」で選んでいる小分け（D-260）。過去問のタブを閉じても、アプリを開き直しても残す
  const [pastJoi, setPastJoi] = useState<JoiKind>("joi-yo1");
  // ファイルのタブが替わったら（開いた・選んだ・デバッグで止まった行へ移ったなど）、ファイルでないタブから離れる。
  // 手前だったファイルのタブを閉じた・消した・名前を変えたことで替わったときは離れない（裏のタブを閉じても、
  // 設定・過去問のタブは手前のまま。C-8）
  const previousActiveRef = useRef(tabs.activePath);
  useEffect(() => {
    const previous = previousActiveRef.current;
    previousActiveRef.current = tabs.activePath;
    if (previous !== null && !tabs.tabs.some((tab) => tab.path === previous)) {
      return;
    }
    setExtraActive(null);
  }, [tabs.activePath]);
  // 起動のときの読み戻し。上の effect より後に置く（同じ描画でタブを開き直しても、こちらが後で決める）
  useEffect(() => {
    if (!restored) {
      return;
    }
    const saved = savedExtraRef.current;
    const open = EXTRA_KINDS.filter((kind) => saved[kind] === "open" || saved[kind] === "active");
    if (open.length > 0) {
      setExtraOpen(open);
      setExtraActive(EXTRA_KINDS.find((kind) => saved[kind] === "active") ?? null);
    }
  }, [restored]);
  function openExtra(kind: ExtraKind) {
    setExtraOpen((current) => (current.includes(kind) ? current : [...current, kind]));
    setExtraActive(kind);
  }
  function closeExtra(kind: ExtraKind) {
    setExtraOpen((current) => current.filter((item) => item !== kind));
    setExtraActive((current) => (current === kind ? null : current));
  }
  // 中央の「グラフ」のタブ（Phase 49）。result が null なら、入力を貼り付けるために開く（開いていれば、手前に出すだけ）
  const [graphRequest, setGraphRequest] = useState<GraphRequest | null>(null);
  function showGraph(result: CaseResult | null) {
    if (result !== null) {
      const source = testTarget ? `${testTarget.package}:${testTarget.bin}` : null;
      // 先頭だけの入力を描くと、違う図になる（E-14）
      const truncated = result.inputTruncated;
      setGraphRequest({ text: truncated ? "" : result.input, name: result.name, source, truncated });
    } else if (!extraOpen.includes("graph")) {
      setGraphRequest({ text: "", name: null, source: null, truncated: false });
    }
    openExtra("graph");
  }
  // 中央の「移り変わり」のタブ（kp。Phase 53。D-291）。記録したときの main.kp と一緒に持つ。seq は記録ごとの番号
  const [trace, setTrace] = useState<{ path: string; doc: Text; traced: Traced | null; seq: number } | null>(null);
  // タブを離れたときに見ていた行。main.kp が記録したときのままなら、エディタで強調する
  const [traceLine, setTraceLine] = useState<number | null>(null);
  function showTrace(path: string, doc: Text, traced: Traced | null) {
    setTrace((current) => ({ path, doc, traced, seq: (current?.seq ?? 0) + 1 }));
    setTraceLine(null);
    openExtra("trace");
  }
  const tracedLine: StoppedLine | null =
    trace !== null &&
    traceLine !== null &&
    extraOpen.includes("trace") &&
    tabs.activePath === trace.path &&
    tabs.stateOf(trace.path)?.doc.eq(trace.doc)
      ? { key: trace.path, line: traceLine }
      : null;
  const extraState = (kind: ExtraKind) =>
    extraOpen.includes(kind) ? (extraActive === kind ? "active" : "open") : "closed";
  // ローカル版の「コードをコピー」（「提出」の場所。D-280）でコピーするファイル。作業領域の、展開できる言語のものだけ
  const copyPath =
    extraActive === null &&
    activeTab !== null &&
    !activeTab.readOnly &&
    !isAppKey(activeTab.path) &&
    (editorLanguageOf(activeTab.path) !== null || isKpPath(activeTab.path))
      ? activeTab.path
      : null;
  // 「C++ を見る」の対象（開いている .kp。D-287）
  const kpPath = copyPath !== null && isKpPath(copyPath) ? copyPath : null;
  // コードの 1 行目の上に出すもの（D-292）。テスト・計測は、実行の対象のコードだけ。
  // 「C++」は、どの .kp にも出す
  const lens: LensItem[] = [];
  const lensPath = activeTab && !activeTab.readOnly && !isAppKey(activeTab.path) ? activeTab.path : null;
  if (
    lensPath !== null &&
    targetFiles.has(lensPath) &&
    (editorLanguageOf(lensPath) !== null || isKpPath(lensPath))
  ) {
    const add = (id: LensId, view: ButtonView, label: string, title: string) =>
      lens.push({
        id,
        label: view.label === "停止" ? "停止" : label,
        title: view.disabledReason ?? (view.label === "停止" ? withShortcut("停止", "stop") : title),
        disabled: view.disabledReason !== null,
      });
    // サンプルテストで検査もする設定なら、要らない（D-295）
    if (isKpPath(lensPath) && !problemSettings.kpCheck) {
      add(
        "check",
        buttons.check,
        "検査",
        "検査付きで実行：すべてのテストケースを、範囲外・オーバーフローなどの検査を付けて動かし、止まった行と理由を出します",
      );
    }
    add("random", buttons.random, "ランダム", "ランダムテスト：生成器の入力で、解答と愚直解の出力を比べます");
    add("interactive", buttons.interactive, "対話", "対話テスト：ジャッジのプログラムとやり取りさせて確かめます");
    add("complexity", buttons.complexity, "計算量", "生成器に大きさの割合を渡し、解答の時間の伸び方を測ります");
    if (isKpPath(lensPath)) {
      add("profile", buttons.profile, "回数", "回数を測る：input.txt で動かし、行ごとの実行回数を色で出します");
    }
  }
  if (kpPath !== null) {
    lens.push({
      id: "cpp",
      label: "C++",
      title: "C++ を見る：この .kp を変換した C++（提出するもの）を、読み取り専用のタブで開きます",
      disabled: false,
    });
  }
  function pressLens(id: LensId) {
    if (id !== "cpp") {
      void handleStart(id);
    } else if (kpPath !== null) {
      void showKpCpp(kpPath);
    }
  }
  function stopCurrent() {
    stopRequestedRef.current = true;
    void stopRun();
  }
  const submitView = ONLINE
    ? submitButton(runState, target !== null, !untrusted, currentProblem !== null, sending)
    : copyButton(runState, copyPath !== null, sending);
  const submitHint = ONLINE
    ? `${withShortcut("提出", "submit")}${currentProblem ? `・AtCoder に提出：${currentProblem.task}（送る前に確かめます）` : ""}`
    : `${withShortcut("コードをコピー", "submit")}・${copyPath ?? ""} を 1 つのファイルにまとめて、クリップボードに入れます`;
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const startup = await loadAppState();
        if (cancelled) {
          return;
        }
        const settingsProblem = applySettings(startup.settings);
        setAppearance(startup.settings.appearance);
        setSubmitSettings(startup.settings.submit);
        setNotifySettings(startup.settings.notify);
        setDiscordSettings(startup.settings.discord);
        setAtcoderProblemsSettings(startup.settings.atcoderProblems);
        setStandingsSettings(startup.settings.standings);
        setProblemSettings(startup.settings.problem);
        setPythonSettings(startup.settings.python);
        if (settingsProblem) {
          setError(settingsProblem);
        }
        void reloadSnippetsFile(true);
        if (startup.layout) {
          const l = startup.layout;
          setSidebar({ width: l.sidebarWidth, visible: l.sidebarVisible });
          setSidebarView(sidebarViewOf(l.sidebarView));
          savedExtraRef.current = {
            past: l.pastProblems ?? "closed",
            settings: l.settingsTab ?? "closed",
            // 「グラフ」「移り変わり」のタブは、再起動では戻さない（元の入力・記録を保存していない）
            graph: "closed",
            trace: "closed",
          };
          setPastJoi(joiKindOf(l.pastJoi ?? ""));
          setRightColumn({ width: l.rightWidth, visible: l.rightVisible });
          setBottomPanel({ ratio: l.bottomRatio, visible: l.bottomVisible });
          setBottomRightPanel({ ratio: l.bottomRightRatio, visible: l.bottomRightVisible });
          setMinimapVisible(l.minimapVisible);
          setTraceRatio(clamp(l.traceRatio, 0.1, 0.9));
        }
        if (startup.workspaceName) {
          setWorkspaceName(startup.workspaceName);
          setTrusted(startup.workspaceTrusted);
          void refreshHistory();
          // 開いていたタブを順に開き直す。なくなったファイルは開かない
          for (const path of startup.tabs) {
            await tabs.open(path, { quiet: true });
          }
          if (startup.activeTab && tabs.stateOf(startup.activeTab)) {
            tabs.setActivePath(startup.activeTab);
          }
        }
      } catch (e) {
        setError(String(e));
      } finally {
        if (!cancelled) {
          setRestored(true);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
    // 起動したときに一度だけ行う
  }, []);

  async function handleOpenFile(path: string) {
    setError(null);
    // すでに手前のファイルを開き直したときも、ファイルでないタブから離れる
    setExtraActive(null);
    await tabs.open(path);
  }

  // フォルダの名前の変更・削除（Phase 8 作業 4。D-157）。中のファイルのタブ（作業領域の中のもの）と、ブレークポイントのパス。
  // rust-analyzer の起動し直しは、タブの付け替えを画面に描いたあと（エディタが新しいパスを持ってから）に行う
  const [lspRestartRequest, setLspRestartRequest] = useState(0);
  useEffect(() => {
    if (lspRestartRequest > 0) {
      restartRustAnalyzer();
    }
  }, [lspRestartRequest]);
  function tabsUnder(folder: string) {
    return tabs.tabs.map((tab) => tab.path).filter((path) => path.startsWith(`${folder}/`));
  }
  function breakpointsUnder(folder: string) {
    return allBreakpoints()
      .map((item) => item.path)
      .filter((path) => path.startsWith(`${folder}/`));
  }
  // 名前を変える前に、中のタブを保存する。1 つでも保存できなければ変えない
  async function prepareRenameFolder(folder: string): Promise<boolean> {
    for (const path of tabsUnder(folder)) {
      if (!(await tabs.prepareRename(path))) {
        return false;
      }
    }
    return true;
  }
  // 中のタブ・ブレークポイントを新しいパスに付け替える。タブがあれば rust-analyzer を起動し直す（新しい場所で開き直す）
  function handleRenamedFolder(from: string, to: string) {
    const moved = tabsUnder(from);
    for (const path of moved) {
      tabs.renamePath(path, to + path.slice(from.length));
    }
    for (const path of breakpointsUnder(from)) {
      renameBreakpoints(path, to + path.slice(from.length));
    }
    if (moved.length > 0) {
      setLspRestartRequest((count) => count + 1);
    }
  }
  // 中のタブを閉じ、ブレークポイントを消す。タブがあれば rust-analyzer を起動し直す
  function handleDeletedFolder(folder: string) {
    const closed = tabsUnder(folder);
    for (const path of closed) {
      tabs.discard(path);
    }
    for (const path of breakpointsUnder(folder)) {
      setBreakpoints(path, [], "user");
    }
    if (closed.length > 0) {
      setLspRestartRequest((count) => count + 1);
    }
  }

  // 「コンテストを作る」を開いている（Phase 7a。D-151）
  const [contestOpen, setContestOpen] = useState(false);
  // 問題のパッケージを作った：ファイル一覧を読み直し、その src/main.rs（C++ なら main.cpp、Python なら main.py）を開く（開けば、問題はフォルダ名から決まる。D-117）
  function handlePackagesCreated(main: string | null) {
    setTreeRefreshKey((key) => key + 1);
    if (main) {
      void handleOpenFile(main);
    }
  }

  function toggleSidebar() {
    setSidebar((current) => ({ ...current, visible: !current.visible }));
  }

  // アクティビティバー・⇧⌘E などで、サイドバーの中身を選ぶ（D-182）。いま出している中身なら、サイドバーを閉じる
  function showSidebarView(view: SidebarView) {
    if (sidebar.visible && sidebarView === view) {
      setSidebar((current) => ({ ...current, visible: false }));
      return;
    }
    setSidebarView(view);
    setSidebar((current) => ({ ...current, visible: true }));
    if (view === "search") {
      // 入力欄に移る。エディタで 1 行の中を選んでいれば、それを探す（VS Code と同じ）
      setSearchRequest((current) => ({ seq: current.seq + 1, text: selectedTextForSearch() }));
    }
  }

  // エディタで選んでいる文字（1 行の中・200 文字まで）。なければ null
  function selectedTextForSearch(): string | null {
    const state = tabs.activePath ? tabs.stateOf(tabs.activePath) : undefined;
    const selection = state?.selection.main;
    if (!state || !selection || selection.empty) {
      return null;
    }
    const text = state.sliceDoc(selection.from, selection.to);
    return text.includes("\n") || text.length > 200 ? null : text;
  }

  // 検索の当たりを押した：そのファイルを開き、その行・列へ移る（D-183）
  async function openSearchMatch(path: string, line: number, column: number) {
    setError(null);
    await tabs.open(path);
    if (tabs.stateOf(path)) {
      revealSeq.current += 1;
      setReveal({ key: path, line, column, seq: revealSeq.current });
    }
  }

  // 置換・元に戻すで書き換えたファイルのうち、開いているタブを読み直す（置換の前に保存してあるので、編集は失われない。D-184）
  async function reloadReplaced(paths: string[]) {
    for (const path of paths) {
      if (tabs.tabs.some((tab) => tab.path === path && !tab.readOnly)) {
        await tabs.reload(path);
      }
    }
  }

  // 探す前に、未保存のタブを保存する（検索はディスクの中身を見る。自動保存〔D-037〕と同じ扱い）
  async function saveBeforeSearch() {
    const failed = await tabs.saveAllReporting();
    if (failed.length > 0) {
      showError(`保存できないタブがあります（検索は保存してある中身で探します）：${failed.join("、")}`);
    }
  }

  // キー割り当て・メニューから呼ぶ操作（D-052・D-083）
  function runCommand(command: Command) {
    if (command === "toggleSidebar") {
      toggleSidebar();
    } else if (command === "save") {
      // 過去問のタブが手前のときは、隠れているファイルを保存しない
      if (extraActive !== null) {
        return;
      }
      // ⌘S：整形してから、すぐ保存する（D-135）。整形できなければ、整形せずに保存する
      void (async () => {
        await formatBeforeSave(tabs.activePath);
        await tabs.saveActive();
      })();
    } else if (command === "closeTab") {
      // 過去問のタブが手前なら、それを閉じる（隠れているファイルのタブは閉じない）
      if (extraActive !== null) {
        closeExtra(extraActive);
        return;
      }
      // 開いているタブがなければ何もしない
      if (tabs.activePath) {
        setError(null);
        void tabs.close(tabs.activePath);
      }
    } else if (command === "openFolder") {
      void handleOpenWorkspace();
    } else if (command === "run" || command === "test") {
      // 待機中だけ始める。実行中は何もしない（D-101）。検査の間は、検査を止めて始める（D-307）
      if (!runningRef.current || currentRunRef.current?.inspecting) {
        void handleStart(command === "test" ? "test" : "run");
      }
    } else if (command === "stop") {
      // 通常実行・サンプルテスト・デバッグのどれでも止める（D-101・D-146 2.5）
      if (runningRef.current) {
        stopRequestedRef.current = true;
        void stopRun();
      }
    } else if (command === "debug") {
      // F5：デバッグ中なら続行（動いていれば一時停止）、待機中なら始める（D-146 2.5）
      if (runState === "debugging") {
        if (debug.view.phase === "stopped") {
          debug.step("continue");
        } else if (debug.view.phase === "running") {
          debug.step("pause");
        }
      } else if (
        (!runningRef.current || currentRunRef.current?.inspecting) &&
        buttons.debug.disabledReason === null
      ) {
        void handleStart("debug");
      }
    } else if (command === "toggleBreakpoint") {
      // F9：カーソルの行のブレークポイント（D-146 2.5）
      toggleBreakpointAtCursor();
    } else if (command === "stepOver" || command === "stepIn" || command === "stepOut") {
      // F10・F11・⇧F11：止まっているときだけ（D-146 2.5）
      if (runState === "debugging" && debug.view.phase === "stopped") {
        debug.step(command === "stepOver" ? "next" : command);
      }
    } else if (command === "submit") {
      // 提出（初期の割り当てはない。settings.json で割り当てたとき。D-148 §2.2）。ボタンと同じく、送る前の確かめ（D-162）を通る
      if (submitView.disabledReason === null) {
        void (ONLINE ? handleSubmit() : handleCopySource());
      }
    } else if (command === "goToDefinition") {
      // 定義へジャンプ（F12。D-133）。LSP につながっていなければ何もしない
      goToDefinition();
    } else if (command === "findReferences") {
      // 参照検索（⇧F12。D-133）
      void findAllReferences();
    } else if (command === "formatDocument") {
      // 整形（⇧⌥F。D-133）
      formatActiveDocument();
    } else if (command === "renameSymbol") {
      // 名前の変更（F2。kp だけ。D-297）
      renameAtCursor();
    } else if (command === "showSignature") {
      // 引数のヒント（⇧⌘Space。D-297）
      showSignature();
    } else if (command === "openSettings") {
      // 設定（⌘,。D-159）
      void openSettings();
    } else if (command === "showExplorer") {
      showSidebarView("files");
    } else if (command === "showSearch") {
      showSidebarView("search");
    } else if (command === "showDebug") {
      showSidebarView("debug");
    } else if (command === "showContest") {
      showSidebarView("contest");
    } else if (command === "showMemo") {
      showSidebarView("memo");
    } else if (command === "showLibrary") {
      showSidebarView("library");
    }
  }

  // 設定の画面を開く（作業 6b）。開く前に settings.json を読み直し、外での変更を画面に入れる
  // 設定の画面の形（Phase 26。D-246）が VS Code 風なら、中央の「設定」のタブで開く
  async function openSettings() {
    // 外で settingsUi を変えた直後も、読み直した値で形を決める（C-9）
    const current = await reloadSettingsReporting();
    if (current?.settingsUi === "editor") {
      openExtra("settings");
    } else {
      setSettingsOpen(true);
    }
  }

  // 設定の画面で保存できた（今の形・VS Code 風の両方）。App は見た目と各設定を覚える
  function saveSettingsState(
    saved: Appearance,
    submit: SubmitSettings,
    notify: NotifySettings,
    discord: DiscordSettings,
    atcoderProblems: AtcoderProblemsSettings,
    problem: ProblemSettings,
    python: PythonChoice,
    standings: StandingsSettings,
  ) {
    setAppearance(saved);
    setSubmitSettings(submit);
    setNotifySettings(notify);
    setDiscordSettings(discord);
    setAtcoderProblemsSettings(atcoderProblems);
    setStandingsSettings(standings);
    setProblemSettings(problem);
    setPythonSettings((current) => ({ ...current, ...python }));
    // settings.json のタブを開いていれば、新しい中身に読み直す（未保存の編集があれば、そのまま。保存のときに外での変更として聞く）
    void reloadAppTab(SETTINGS_JSON);
  }

  // アプリのフォルダのファイルのタブを開いていて、未保存の編集がなければ読み直す（設定の画面・取り込みで書き換えたとき。D-247）
  async function reloadAppTab(name: string) {
    const key = appKey(name);
    if (tabs.tabs.some((tab) => tab.path === key && !tab.dirty)) {
      await tabs.reload(key);
    }
  }

  // settings.json・言語のスニペットのファイルを、IDE のタブで開く（設定の画面の「JSON で開く」「ファイルを開く」。D-247。
  // 今までは既定のテキストエディタで開いていた〔D-159・D-187〕）。なければ Rust 側が既定の中身で作る
  async function openAppFile(name: string) {
    await handleOpenFile(appKey(name));
  }
  function openSettingsJson() {
    void openAppFile(SETTINGS_JSON);
  }
  async function openSnippetsTab(language: Language) {
    await openAppFile(snippetsFile(language));
  }

  // メニューの「rust-analyzer を再起動」（D-130。キー割り当ては置かない）。
  // 信頼していないフォルダでは、rust-analyzer を動かさない（D-128）ので、実行ログに理由を出す
  function restartRustAnalyzer() {
    if (workspaceName === null) {
      return;
    }
    if (untrusted) {
      setRunLog((log) =>
        appendLog(log ?? [], "lsp", "[言語サーバー] フォルダを信頼していないので、再起動できません\n"),
      );
      return;
    }
    restartLsp();
  }

  // 定義ジャンプ・参照の一覧から、別のファイルをタブで開く（editor/workspace.ts）。
  // 作業領域の中は通常のタブ（開けたら true）、外の標準ライブラリ・依存クレートのソースは読み取り専用のタブ
  // （開けたら null、開けなければ理由。D-133）
  const openFileRef = useRef({
    workspace: async (_path: string): Promise<boolean> => false,
    readOnly: async (_uri: string): Promise<string | null> => "開けません",
  });
  openFileRef.current = {
    workspace: async (path) => {
      await tabs.open(path);
      return tabs.stateOf(path) !== undefined;
    },
    readOnly: (uri) => tabs.openReadOnly(uri),
  };
  useEffect(() => {
    setFileOpener({
      workspace: (path) => openFileRef.current.workspace(path),
      readOnly: (uri) => openFileRef.current.readOnly(uri),
    });
  }, []);

  // キーとメニューの処理は最初に一度だけ登録するので、最新の操作を参照で渡す
  const runCommandRef = useRef(runCommand);
  runCommandRef.current = runCommand;
  const restartRef = useRef(restartRustAnalyzer);
  restartRef.current = restartRustAnalyzer;

  // キー割り当て（D-022・D-051・D-052）
  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      // 設定の画面を開いている間は、キー割り当ての操作をしない（画面がキーを受け取る）
      if (settingsOpenRef.current) {
        return;
      }
      // 日本語入力の変換中のキー（F6〜F10 の変換など）は、入力に任せる（C-5）
      if (isImeKey(event)) {
        return;
      }
      const command = findCommand(event);
      if (!command) {
        return;
      }
      event.preventDefault();
      // 押し続けたときの繰り返しでは実行しない
      if (event.repeat) {
        return;
      }
      runCommandRef.current(command);
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  // メニューの「フォルダを開く…」「タブを閉じる」（D-083）。Rust 側から "menu-command" のイベントで届く
  useEffect(() => {
    const unlisten = listen<string>("menu-command", (event) => {
      if (event.payload === "openFolder" || event.payload === "closeTab" || event.payload === "openSettings") {
        runCommandRef.current(event.payload);
      } else if (event.payload === "restartRustAnalyzer") {
        restartRef.current();
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  // ウィンドウのフォーカスが外れたら、未保存のタブをすべて保存する（D-037）。
  // フォーカスが戻ったら、開いているファイルが外部で変更されていないかを確かめる（D-038）
  // 窓に戻ったときは、開いているファイルが外で変わったかを確かめ（D-038）、ファイル一覧も読み直す（D-156）。
  // settings.json が変わっていれば読み直して、すぐ使う（D-159）
  const refreshOnFocus = () => {
    setTreeRefreshKey((key) => key + 1);
    void reloadSettingsOnFocus();
    void reloadSnippetsFile(false);
    return tabs.checkExternalChanges();
  };

  // 言語ごとのスニペットのファイルを読み直す（Phase 13 作業 1。D-186。言語ごとは D-213、Python は D-227）。force でなければ、
  // 最後に読んだときから変わっていたときだけ。読めない項目は名前つきで知らせ（ほかは使う）、ファイル全体が読めなければ、
  // 前のスニペットのまま知らせる
  async function reloadSnippetsFile(force: boolean) {
    for (const language of ["rust", "cpp", "python", "kp"] as const) {
      try {
        const loaded = await reloadSnippets(force, language);
        if (loaded) {
          setSnippets(language, loaded.snippets);
          setSnippetsView((current) => ({ ...current, [language]: { loaded, error: null } }));
          if (loaded.problems.length > 0) {
            setError(
              `${snippetsFile(language)} の読めない項目があります（ほかは使えます）：${loaded.problems.join("、")}`,
            );
          }
        }
      } catch (e) {
        setError(String(e));
        setSnippetsView((current) => ({ ...current, [language]: { ...current[language], error: String(e) } }));
      }
    }
  }

  // VS Code の言語のスニペットを取り込み（確認のダイアログは Rust 側）、読み直す。設定の画面に出す知らせを返す（D-187）
  async function importSnippets(language: Language): Promise<string | null> {
    const done = await importVscodeSnippets(language);
    if (done.cancelled) {
      return null;
    }
    await reloadSnippetsFile(true);
    await reloadAppTab(snippetsFile(language));
    const parts = [`VS Code のスニペット ${done.count} 件を ${snippetsFile(language)} に取り込みました`];
    if (done.problems > 0) {
      parts.push(`読めない項目が ${done.problems} 個あります`);
    }
    if (done.backup) {
      parts.push(`前の ${snippetsFile(language)} は ${done.backup} に退避しました`);
    }
    return parts.join("。");
  }

  // 読めないときは、今の設定のまま知らせる（退避はしない。D-159）
  async function reloadSettingsOnFocus() {
    await reloadSettingsReporting();
  }
  // 読み直して、今の見た目の設定を返す（変わっていなければ今のもの、読めなければ null）。React の状態は同じ処理の中では
  // 新しくならないので、読み直した値をすぐ使うときはこちらを使う（C-9）
  async function reloadSettingsReporting(): Promise<Appearance | null> {
    try {
      const settings = await reloadSettings();
      if (settings) {
        setError(applySettings(settings));
        setAppearance(settings.appearance);
        setSubmitSettings(settings.submit);
        setNotifySettings(settings.notify);
        setDiscordSettings(settings.discord);
        setAtcoderProblemsSettings(settings.atcoderProblems);
        setStandingsSettings(settings.standings);
        setProblemSettings(settings.problem);
        setPythonSettings(settings.python);
        setSettingsSeq((seq) => seq + 1);
        return settings.appearance;
      }
      return appearance;
    } catch (e) {
      setError(String(e));
      return appearance;
    }
  }
  const focusHandlersRef = useRef({ blur: tabs.saveAll, focus: refreshOnFocus });
  focusHandlersRef.current = { blur: tabs.saveAll, focus: refreshOnFocus };
  useEffect(() => {
    const onBlur = () => void focusHandlersRef.current.blur();
    const onFocus = () => void focusHandlersRef.current.focus();
    window.addEventListener("blur", onBlur);
    window.addEventListener("focus", onFocus);
    return () => {
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  // レイアウトと開いているタブを state.json に保存する（作業 6）
  function persistState(): Promise<void> {
    return saveAppState(
      {
        sidebarWidth: sidebar.width,
        sidebarVisible: sidebar.visible,
        rightWidth: rightColumn.width,
        rightVisible: rightColumn.visible,
        bottomRatio: bottomPanel.ratio,
        bottomVisible: bottomPanel.visible,
        bottomRightRatio: bottomRightPanel.ratio,
        bottomRightVisible: bottomRightPanel.visible,
        sidebarView,
        pastProblems: extraState("past"),
        settingsTab: extraState("settings"),
        pastJoi,
        minimapVisible,
        traceRatio,
      },
      // 読み取り専用のタブ（作業領域の外のソース）と、アプリのフォルダのファイルのタブ（D-247）は、再起動では戻さない
      tabs.tabs.filter((tab) => !tab.readOnly && !isAppKey(tab.path)).map((tab) => tab.path),
      activeTab?.readOnly || (activeTab && isAppKey(activeTab.path)) ? null : tabs.activePath,
    );
  }

  // レイアウト・開いているタブが変わってから 0.5 秒後に保存する（作業 6。ドラッグの途中で書き続けないため）
  const tabPaths = tabs.tabs
    .filter((tab) => !tab.readOnly && !isAppKey(tab.path))
    .map((tab) => tab.path)
    .join("\n");
  useEffect(() => {
    if (!restored) {
      return;
    }
    const timer = setTimeout(() => {
      persistState().catch((e) => setError(String(e)));
    }, 500);
    return () => clearTimeout(timer);
    // persistState は上の値だけを使う
  }, [
    restored,
    sidebar,
    sidebarView,
    rightColumn,
    bottomPanel,
    bottomRightPanel,
    tabPaths,
    tabs.activePath,
    workspaceName,
    extraOpen,
    extraActive,
    pastJoi,
    minimapVisible,
    traceRatio,
  ]);

  // ウィンドウを閉じる・アプリを終える前に、未保存のタブ・メモ・設定と state.json を保存する（D-084）。
  // Rust 側が閉じるのを止めて "close-requested" を送ってくる。保存できたら閉じる。保存できないタブがあれば、
  // 変更を捨てて終了するかを聞き、捨てないなら閉じるのをやめる。state.json を書けないだけなら閉じる
  // （レイアウトが次に戻らないだけで、データは失われない。Phase 10 作業 1。D-164）
  const settingsFlushRef = useRef<(() => Promise<boolean>) | null>(null);
  const beforeCloseRef = useRef(async () => {});
  beforeCloseRef.current = async () => {
    const failed = await tabs.saveAllReporting();
    // 待っている間のメモと設定も保存する（E-7）
    await saveMemoDrafts(changeMemo).catch(() => {});
    failed.push(...unsavedMemos().map((id) => `メモ（${id}）`));
    if (settingsFlushRef.current && !(await settingsFlushRef.current())) {
      failed.push("設定（settings.json）");
    }
    try {
      await persistState();
    } catch (e) {
      setError(String(e));
    }
    if (failed.length === 0 || (await askDiscardChanges(failed, "quit"))) {
      await finishClose();
    } else {
      setError("保存できなかったファイルがあるので、閉じるのをやめました");
      await cancelClose();
    }
  };
  useEffect(() => {
    const unlisten = listen("close-requested", () => void beforeCloseRef.current());
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  // ウィンドウの幅に合わせて、ファイル一覧・右列を細くする（D-017）
  const [windowWidth, setWindowWidth] = useState(window.innerWidth);
  useEffect(() => {
    const onResize = () => setWindowWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  const { sidebarWidth, rightWidth } = fitColumns(windowWidth, sidebar, rightColumn);

  function dragSidebar(clientX: number) {
    const width = clientX - ACTIVITYBAR_WIDTH;
    if (shouldCollapse(width, SIDEBAR_MIN)) {
      setSidebar((current) => ({ ...current, visible: false }));
      return;
    }
    const max = window.innerWidth - ACTIVITYBAR_WIDTH - rightWidth - CENTER_MIN;
    setSidebar({ width: clamp(width, SIDEBAR_MIN, max), visible: true });
  }

  function dragRightColumn(clientX: number) {
    const width = window.innerWidth - clientX;
    if (shouldCollapse(width, RIGHT_COLUMN_MIN)) {
      setRightColumn((current) => ({ ...current, visible: false }));
      return;
    }
    const max = window.innerWidth - ACTIVITYBAR_WIDTH - sidebarWidth - CENTER_MIN;
    setRightColumn({ width: clamp(width, RIGHT_COLUMN_MIN, max), visible: true });
  }

  function dragPanel(
    column: HTMLElement | null,
    clientY: number,
    setPanel: (update: (current: PanelState) => PanelState) => void,
  ) {
    if (!column) {
      return;
    }
    const next = panelFromDrag(column, clientY);
    setPanel((current) => next ?? { ...current, visible: false });
  }

  const discordStatus = useDiscord(
    discordSettings,
    currentProblem,
    tabs.activePath ? editorLanguageOf(tabs.activePath) : null,
  );

  return (
    <div
      className="app"
      style={{
        gridTemplateColumns: `${ACTIVITYBAR_WIDTH}px ${sidebarWidth}px 1px minmax(0, 1fr) 1px ${rightWidth}px`,
      }}
    >
      {/* アクティビティバー（D-042・D-045）：サイドバーの中身の「エクスプローラー」「検索」「実行とデバッグ」（D-182）・「コンテスト」（D-218）。
          いま出している中身を押すとサイドバーを閉じる。下端に「設定」（D-159） */}
      <nav className="activitybar">
        {SIDEBAR_VIEWS.map(({ view, label, command }) => {
          const selected = sidebar.visible && sidebarView === view;
          return (
            <button
              key={view}
              type="button"
              className={`activitybar-item ${selected ? "selected" : ""}`}
              data-tip={withShortcut(label, command)}
              aria-label={label}
              aria-pressed={selected}
              onClick={() => showSidebarView(view)}
            >
              <SidebarIcon view={view} />
            </button>
          );
        })}
        {ONLINE && discordSettings.enabled && (
          <button
            type="button"
            className={`activitybar-item activitybar-discord ${discordStatus.state}`}
            data-tip={discordText(discordStatus)}
            aria-label={discordText(discordStatus)}
            onClick={() => void openSettings()}
          >
            <DiscordIcon />
          </button>
        )}
        <button
          type="button"
          className="activitybar-item activitybar-bottom"
          data-tip={withShortcut("設定", "openSettings")}
          aria-label="設定"
          onClick={() => void openSettings()}
        >
          <SettingsIcon />
        </button>
      </nav>

      {/* サイドバー：中身はアクティビティバーで切り替える（D-182）。切り替えても中身（開いたフォルダ・変数など）が
          残るように、どれも置いたままにして、選んでいないものを隠す */}
      <aside className="sidebar" hidden={!sidebar.visible}>
        {untrusted && (
          <div className="trust-banner">
            <span>このフォルダは信頼していないので、言語サーバー（rust-analyzer・clangd・basedpyright）・実行・テストを使いません。</span>
            <button type="button" className="settings-button" onClick={() => void handleTrust()}>
              信頼する…
            </button>
          </div>
        )}
        <div className="sidebar-view" hidden={sidebarView !== "files"}>
        <PaneBoundary name="ファイル一覧">
        {workspaceName ? (
          <FileTree
            key={workspaceSeq}
            workspaceName={workspaceName}
            activePath={tabs.activePath}
            dirtyPaths={tabs.tabs.filter((tab) => tab.dirty).map((tab) => tab.path)}
            refreshKey={treeRefreshKey}
            onOpenFile={handleOpenFile}
            onCreated={handleOpenFile}
            onBeforeRename={tabs.prepareRename}
            onRenamed={(from, to) => {
              tabs.renamePath(from, to);
              // ブレークポイントも新しい名前に付け替える（D-146 2.6）
              renameBreakpoints(from, to);
            }}
            onDeleted={(path) => {
              tabs.discard(path);
              setBreakpoints(path, [], "user");
            }}
            onBeforeRenameFolder={prepareRenameFolder}
            onRenamedFolder={handleRenamedFolder}
            onDeletedFolder={handleDeletedFolder}
            onRefresh={() => setTreeRefreshKey((key) => key + 1)}
            onError={showError}
            onToggleContest={() => setContestOpen((open) => !open)}
            contestPanel={
              ONLINE ? (
                <ContestCreator
                  hidden={!contestOpen}
                  initialContest={currentProblem?.contest ?? ""}
                  onCreated={handlePackagesCreated}
                  registerRated={problemSettings.registerRated}
                  onReserve={setReservation}
                  onClose={() => setContestOpen(false)}
                />
              ) : (
                <LocalContestCreator
                  hidden={!contestOpen}
                  onCreated={handlePackagesCreated}
                  onClose={() => setContestOpen(false)}
                />
              )
            }
          />
        ) : (
          <>
            <div className="sidebar-title">エクスプローラー</div>
            <button type="button" className="open-folder-button" onClick={handleOpenWorkspace}>
              フォルダを開く
            </button>
          </>
        )}
        </PaneBoundary>
        </div>
        <div className="sidebar-view" hidden={sidebarView !== "search"}>
          <PaneBoundary name="検索">
            <SearchView
              key={workspaceSeq}
              workspaceName={workspaceName}
              request={searchRequest}
              onBeforeSearch={saveBeforeSearch}
              onOpenMatch={(path, line, column) => void openSearchMatch(path, line, column)}
              onReplaced={reloadReplaced}
            />
          </PaneBoundary>
        </div>
        <div className="sidebar-view" hidden={sidebarView !== "debug"}>
          <div className="sidebar-title">実行とデバッグ</div>
          <PaneBoundary name="実行とデバッグ">
            <DebugPanel
              view={debug.view}
              watches={debug.watches}
              watchValues={debug.watchValues}
              breakpoints={breakpointList}
              loadChildren={debug.loadChildren}
              onSelectFrame={debug.selectFrame}
              onAddWatch={debug.addWatch}
              onRemoveWatch={debug.removeWatch}
              onOpenBreakpoint={(path, line) => void openBreakpoint(path, line)}
              onRemoveBreakpoint={removeBreakpoint}
            />
          </PaneBoundary>
        </div>
        {ONLINE && <div className="sidebar-view" hidden={sidebarView !== "contest"}>
          <PaneBoundary name="コンテスト">
            <ContestView
              contest={currentProblem?.contest ?? null}
              currentTask={currentProblem?.task ?? null}
              visible={sidebar.visible && sidebarView === "contest"}
              loggedIn={session?.loggedIn ?? false}
              submissions={submissions}
              onSelectTask={(id) => void openContestTask(id)}
              onLogin={() => void handleLogin()}
              onOpenPast={() => openExtra("past")}
              onStandings={applyStandings}
              onStatus={noteStatus}
              virtualFile={virtualFile}
              onVirtual={setVirtualFile}
            />
          </PaneBoundary>
        </div>}
        <div className="sidebar-view" hidden={sidebarView !== "memo"}>
          <PaneBoundary name="メモ">
            <MemoPanel
              current={currentProblem}
              marks={marks}
              visible={sidebar.visible && sidebarView === "memo"}
              onSave={changeMemo}
              onSelect={(id, contests) => void openContestTask(id, contests)}
            />
          </PaneBoundary>
        </div>
        <div className="sidebar-view" hidden={sidebarView !== "library"}>
          <PaneBoundary name="ライブラリ">
            <LibraryView
              visible={sidebar.visible && sidebarView === "library"}
              activeLanguage={tabs.activePath ? editorLanguageOf(tabs.activePath) : null}
              onInsert={insertLibrary}
              onOpen={openLibrary}
            />
          </PaneBoundary>
        </div>
        {error && (
          <div className="sidebar-error" role="alert">
            {error}
          </div>
        )}
      </aside>

      <Splitter
        orientation="vertical"
        className="splitter-sidebar"
        onDrag={(clientX) => dragSidebar(clientX)}
      />

      {/* ボタンゾーン：問題の選択欄（Phase 3a。D-115）と「実行」「サンプルテスト」（D-044・D-046・D-047・D-100）、右端に残り時間（D-238）。
          収まらないときは横にスクロールする（D-275） */}
      <div
        className="toolbar"
        onWheel={scrollToolbarSideways}
        onScroll={placeToolbarTips}
        onPointerOver={placeToolbarTips}
        onFocus={placeToolbarTips}
      >
        <PaneBoundary name="ツールバー">
        {ONLINE && <ProblemSelector
          current={currentProblem}
          fromFolder={folderProblem !== null && !unlinked}
          onUnlink={folderProblem !== null && !unlinked ? () => setUnlinked(true) : undefined}
          onRelink={
            folderProblem !== null && unlinked
              ? () => {
                  setUnlinked(false);
                  setUnlinkedProblem(null);
                }
              : undefined
          }
          onChoose={chooseProblem}
          onList={setClockContest}
          onError={showError}
        />}
        <RunButtons
          test={buttons.test}
          // 記録している間は、対象が変わっても「停止」を残す
          trace={target?.language === "kp" || runState === "tracing" ? buttons.trace : null}
          stoppable={["running", "inspecting", "checking", "randomTesting", "interactiveTesting", "measuring", "profiling"].includes(runState)}
          debug={buttons.debug}
          submit={submitView}
          submitHint={submitHint}
          debugging={
            runState === "debugging" && debug.view.phase !== null ? debugButtons(debug.view.phase) : null
          }
          targetLabel={targetLabel}
          onTest={() => void handleStart("test")}
          onTrace={() => void handleStart("trace")}
          onStop={stopCurrent}
          onDebug={() => void handleStart("debug")}
          onDebugAction={(action: StepAction) => debug.step(action)}
          onDebugStop={stopCurrent}
          onSubmit={() => void (ONLINE ? handleSubmit() : handleCopySource())}
        />
        {/* 右端：コンテストの開始までの時間・残り時間（Phase 22。D-238） */}
        {ONLINE && <span className="toolbar-right">
        <VirtualClock current={virtualFile?.current ?? null} />
        <ContestClock contest={reservedContest ?? clockContest} />
        {reservedContest && (
          <span className="contest-reservation" title="開始の 1 秒後に「コンテストを作る」で作ります（アプリを閉じると予約は消えます）">
            予約：{reservedContest} を作ります
            <button type="button" className="contest-reservation-cancel" onClick={() => reservation && void cancelReservation(reservation.token).catch((e) => showError(String(e)))}>
              取り消す
            </button>
          </span>
        )}
        </span>}
        </PaneBoundary>
      </div>

      <div className="center-column" ref={centerColumnRef}>
        {/* エディタ（CodeMirror 6）。ファイルの読み書きは作業 4・5 で加える */}
        <main
          className={`editor ${extraActive !== null ? "extra-active" : ""}`}
          style={{ flexGrow: bottomPanel.visible ? 1 - bottomPanel.ratio : 1 }}
        >
          {/* サイドバーを閉じているとき（⌘B）も、知らせが見えるように、エディタの上にも出す（Phase 10 作業 7） */}
          {error && !sidebar.visible && (
            <div className="editor-error" role="alert">
              <span className="editor-error-text">{error}</span>
              <button type="button" className="editor-error-close" aria-label="知らせを消す" onClick={() => setError(null)}>
                ×
              </button>
            </div>
          )}
          <PaneBoundary name="エディタ">
          <TabBar
            tabs={tabs.tabs}
            activePath={tabs.activePath}
            extras={extraOpen.map((kind) => ({
              label: EXTRA_LABELS[kind],
              active: extraActive === kind,
              onSelect: () => setExtraActive(kind),
              onClose: () => closeExtra(kind),
            }))}
            onSelect={(path) => {
              setExtraActive(null);
              tabs.setActivePath(path);
            }}
            onClose={(path) => {
              setError(null);
              void tabs.close(path);
            }}
          />
          {/* 設定2は、開いている間は画面に置いたままにし、手前でないときは隠す（検索語・選んだ分類を残す。C-8） */}
          {extraOpen.includes("settings") && appearance && (
            <SettingsEditor
              hidden={extraActive !== "settings"}
              appearance={appearance}
              submit={submitSettings}
              notify={notifySettings}
              discord={discordSettings}
              atcoderProblems={atcoderProblemsSettings}
              standings={standingsSettings}
              problem={problemSettings}
              python={pythonSettings}
              resetSeq={settingsSeq}
              flushRef={settingsFlushRef}
              onSaved={saveSettingsState}
              onReload={reloadSettingsOnFocus}
              onOpenJson={openSettingsJson}
              snippets={snippetsView}
              onOpenSnippets={openSnippetsTab}
              onImportSnippets={importSnippets}
              onSwitchToDialog={() => {
                closeExtra("settings");
                setSettingsOpen(true);
              }}
            />
          )}
          {/* 貼り付けた入力と、直した読み方を残すため、開いている間は置いたままにする */}
          {extraOpen.includes("graph") && graphRequest && (
            <GraphView request={graphRequest} hidden={extraActive !== "graph"} />
          )}
          {/* 見ていた位置を残すため、開いている間は置いたままにする */}
          {extraOpen.includes("trace") && trace && (
            <TraceView
              key={trace.seq}
              source={trace.doc.toString()}
              traced={trace.traced}
              hidden={extraActive !== "trace"}
              onLeave={setTraceLine}
              onClose={() => closeExtra("trace")}
              ratio={traceRatio}
              onRatio={setTraceRatio}
            />
          )}
          {!ONLINE && extraActive === "past" && (
            <RecordsView
              current={currentProblem}
              onSelect={(id) => void openContestTask(id)}
              marks={marks}
              onRetry={changeRetry}
            />
          )}
          {ONLINE && extraActive === "past" && (
            <PastProblems
              user={atcoderProblemsSettings.user}
              loggedIn={session?.loggedIn ?? false}
              current={currentProblem}
              onSelect={showProblem}
              marks={marks}
              onRetry={changeRetry}
              joiKind={pastJoi}
              onJoiKind={setPastJoi}
            />
          )}
          {extraActive === null && activeTab?.readOnly && (
            <div className="readonly-banner" title={activeTab.readOnly.location}>
              読み取り専用：{activeTab.readOnly.location}
            </div>
          )}
          {extraActive === null && <Breadcrumbs tab={activeTab} onOpenFile={(path) => void handleOpenFile(path)} />}
          {extraActive === null && heatShown && <HeatBanner profiled={heatShown} onClear={() => setHeat(null)} />}
          <Editor
            activeKey={activeTab?.path ?? null}
            stateOf={tabs.stateOf}
            lspEnabled={!untrusted}
            onUpdate={updateTab}
            reveal={reveal}
            stoppedLine={stoppedLine ?? tracedLine}
            heat={heatShown}
            lens={lens}
            onLens={pressLens}
            minimapOpen={minimapVisible}
            onMinimapToggle={setMinimapVisible}
          />
          </PaneBoundary>
        </main>
        <Splitter
          orientation="horizontal"
          onDrag={(_, clientY) =>
            dragPanel(centerColumnRef.current, clientY, setBottomPanel)
          }
        />
        <section
          className="bottom-panel"
          hidden={!bottomPanel.visible}
          style={{ flexGrow: bottomPanel.ratio }}
        >
          <PaneBoundary name="下部パネル">
          <BottomPanel
            selected={panelTab}
            onSelect={setPanelTab}
            targetLabel={targetLabel}
            lspStatus={lspLabel}
            log={runLog}
            diagnostics={diagnostics}
            testState={testState}
            onOpenLocation={(file, line, column) => void handleOpenLocation(file, line, column)}
            onClearLog={() => setRunLog([])}
            caseRunBlocked={caseRunBlock(runState, testTarget !== null, trusted)}
            onRunCases={(names) =>
              void handleStart(testState?.mode === "interactive" ? "interactive" : "test", names)
            }
            onDebugCase={(name) => void handleStart("debug", undefined, name)}
            onOpenCaseLocation={(file, line, column) =>
              void handleOpenLocation(file, line, column, testTarget ?? undefined)
            }
            onCheckCase={
              testTarget?.language === "kp" && !problemSettings.kpCheck
                ? (name) => void handleStart("check", [name])
                : null
            }
            onProfileCase={
              testTarget?.language === "kp"
                ? (name) => void handleStart("profile", undefined, undefined, { kind: "case", name })
                : null
            }
            onTraceCase={
              testTarget?.language === "kp"
                ? (name) => void handleStart("trace", undefined, undefined, { kind: "case", name })
                : null
            }
            profileBlocked={caseRunBlock(runState, target !== null, trusted)}
            onProfileGenerator={
              target?.language === "kp"
                ? () => void handleStart("profile", undefined, undefined, { kind: "generator" })
                : null
            }
            consoleEntries={consoleEntries}
            consoleBlocked={
              runState !== "debugging"
                ? "デバッグ中に、プログラムが止まっているときだけ使えます"
                : debug.view.phase === "stopped"
                  ? null
                  : "プログラムが止まっているときだけ使えます"
            }
            onEvaluate={(expression) => void handleEvaluate(expression)}
            onSaveExpected={(result) => void handleSaveExpected(result)}
            addCaseBlocked={untrusted ? UNTRUSTED : target ? null : "実行の対象のファイルを開いてください"}
            onAddCase={handleAddCase}
            onShowGraph={showGraph}
            testNotice={testNotice}
            history={workspaceName === null ? null : history}
            onClearHistory={() => void handleClearHistory()}
            onOpenSubmission={handleOpenSubmission}
            historyClearBlocked={runState === "idle" ? null : "別の処理を実行中です"}
          />
          </PaneBoundary>
        </section>
      </div>

      <Splitter
        orientation="vertical"
        className="splitter-right"
        onDrag={(clientX) => dragRightColumn(clientX)}
      />

      <div className="right-column" ref={rightColumnRef} hidden={!rightColumn.visible}>
        <section
          className={ONLINE ? "problem with-tabs" : "problem"}
          style={{ flexGrow: ONLINE && bottomRightPanel.visible ? 1 - bottomRightPanel.ratio : 1 }}
        >
          <PaneBoundary name={ONLINE ? "問題文" : "問題"}>
          {!ONLINE && (
            <LocalProblemPane
              id={currentProblem}
              fromFolder={restartBlocked() === undefined}
              onBack={
                folderProblem !== null && unlinked
                  ? () => {
                      setUnlinked(false);
                      setUnlinkedProblem(null);
                    }
                  : undefined
              }
              timer={problemSettings.timer}
              marks={marks}
              marksReady={marksReady}
              onMark={changeMark}
              onRetry={changeRetry}
              onMemo={changeMemo}
              onRestart={restartProblem}
              onMakeRandom={makeRandomPrograms}
              onOpenRecords={() => openExtra("past")}
            />
          )}
          {ONLINE && (
            <div className="panel-tabs" role="tablist" aria-label="問題文の欄" onWheel={scrollToolbarSideways}>
              {([["problem", "問題文"], ["browser", "ブラウザ"]] as const).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  role="tab"
                  aria-selected={problemTab === id}
                  className={`panel-tab ${problemTab === id ? "active" : ""}`}
                  onClick={() => {
                    setProblemTab(id);
                    if (id === "browser") {
                      setBrowserOpened(true);
                    }
                  }}
                >
                  {label}
                </button>
              ))}
            </div>
          )}
          {ONLINE && browserOpened && <BrowserPane active={problemTab === "browser"} problem={currentProblem} request={browserRequest} />}
          {ONLINE && <div className="problem-body" hidden={problemTab !== "problem"}><ProblemPane
            id={currentProblem}
            target={target}
            untrusted={untrusted}
            onSamplesSaved={() => setTreeRefreshKey((key) => key + 1)}
            canCreate={folderProblem === null || unlinked}
            onPackageCreated={handlePackagesCreated}
            settings={problemSettings}
            marks={marks}
            onMark={changeMark}
            onRetry={changeRetry}
            acceptedAt={currentProblem !== null ? acceptedAtOf(currentProblem.task) : null}
            onOpenInside={(url) => {
              setBrowserRequest({ url });
              setBrowserOpened(true);
              setProblemTab("browser");
            }}
            onOpenMemo={() => {
              setSidebarView("memo");
              setSidebar((current) => ({ ...current, visible: true }));
            }}
            folderBlocked={restartBlocked()}
            onRestart={restartProblem}
            onMakeRandom={makeRandomPrograms}
          /></div>}
          </PaneBoundary>
        </section>
        {ONLINE && <Splitter
          orientation="horizontal"
          onDrag={(_, clientY) =>
            dragPanel(rightColumnRef.current, clientY, setBottomRightPanel)
          }
        />}
        {/* 右下パネル：「提出結果」（Phase 6 作業 3。D-148 §2.7）と「追跡」（Phase 31。D-253）。デバッグ情報はサイドバーに置く（Phase 12 作業 1。D-182） */}
        {ONLINE && <section
          className="bottom-right-panel"
          hidden={!bottomRightPanel.visible}
          style={{ flexGrow: bottomRightPanel.ratio }}
        >
          <PaneBoundary name="右下パネル">
          <BottomRightPanel
            tab={bottomRightTab}
            onTab={setBottomRightTab}
            judging={submissions.some((submission) => submission.tracking)}
          >
            <div className="right-panel-body" hidden={bottomRightTab !== "follow"}>
              <FollowPanel
                contest={currentProblem?.contest ?? null}
                entry={currentProblem ? (followEntries[currentProblem.contest] ?? null) : null}
                loggedIn={session?.loggedIn ?? false}
                loading={followLoading}
                onRefresh={() => void refreshFollow()}
                onLogin={() => void handleLogin()}
              />
            </div>
            <div className="right-panel-body" hidden={bottomRightTab !== "submissions"}>
              <SubmissionPanel
                session={session}
                submissions={submissions}
                notice={submitNotice}
                copyNote={copyNote}
                onLogin={() => void handleLogin()}
                onLogout={() => void handleLogout()}
                onRefresh={(key) => void handleRefreshSubmission(key)}
                onOpenSubmission={handleOpenSubmission}
                onCopyAndOpen={(file, problem) => void handleCopyAndOpen(file, problem)}
              />
            </div>
          </BottomRightPanel>
          </PaneBoundary>
        </section>}
      </div>
      {settingsOpen && appearance && (
        <PaneBoundary name="設定" onClose={() => setSettingsOpen(false)}>
        <SettingsDialog
          appearance={appearance}
          submit={submitSettings}
          notify={notifySettings}
          discord={discordSettings}
          atcoderProblems={atcoderProblemsSettings}
          standings={standingsSettings}
          problem={problemSettings}
          python={pythonSettings}
          resetSeq={settingsSeq}
          onClose={() => setSettingsOpen(false)}
          onSaved={saveSettingsState}
          onReload={reloadSettingsOnFocus}
          onOpenJson={openSettingsJson}
          snippets={snippetsView}
          onOpenSnippets={openSnippetsTab}
          onImportSnippets={importSnippets}
          onSwitchToEditor={() => openExtra("settings")}
        />
        </PaneBoundary>
      )}
    </div>
  );
}

export default App;
