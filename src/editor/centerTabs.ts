// 中央のファイルでないタブ：「過去問」（Phase 24。元の版の D-236・D-242）と「設定」（Phase 26。元の版の D-246。設定2）。
// ファイルのタブ（editor/useTabs.ts）とは別に、App.tsx が「開いているか」と「どれが手前か」だけを持つ。
// 手前は「過去問・設定・ファイルのタブ」のどれか 1 つ（active が null ならファイルのタブ）。tests/centerTabs.test.ts で確かめる
// （Phase 24 の past/pastTab.ts の開く・閉じるを、2 つのタブを扱える形にしてここへ移した）

export type CenterTabId = "past" | "settings";

// タブの列での並び（ファイルのタブの左。docs/windows-features-plan.md 8 章の決めたこと 2）
export const CENTER_TAB_ORDER: readonly CenterTabId[] = ["past", "settings"];

export type CenterTabs = { past: boolean; settings: boolean; active: CenterTabId | null };

export const CENTER_TABS_CLOSED: CenterTabs = { past: false, settings: false, active: null };

// 開いて手前にする（「過去問の一覧」・設定2を開く・タブを押した）
export function openCenterTab(state: CenterTabs, id: CenterTabId): CenterTabs {
  return { ...state, [id]: true, active: id };
}

// 閉じる。手前のものを閉じたら、ファイルのタブを手前にする
export function closeCenterTab(state: CenterTabs, id: CenterTabId): CenterTabs {
  return { ...state, [id]: false, active: state.active === id ? null : state.active };
}

// ファイルのタブを選んだ・ファイルを開いた：ファイルでないタブは開いたまま、後ろにする
export function backToFiles(state: CenterTabs): CenterTabs {
  return state.active === null ? state : { ...state, active: null };
}

// 開いているファイルでないタブ（並びの順）
export function openCenterTabs(state: CenterTabs): CenterTabId[] {
  return CENTER_TAB_ORDER.filter((id) => state[id]);
}

// state.json の layout の項目（前の state.json にないものは undefined）
export type CenterTabsLayout = {
  pastTabOpen?: boolean;
  pastTabActive?: boolean;
  settingsTabOpen?: boolean;
  settingsTabActive?: boolean;
};

// state.json から戻す。手前なのに開いていない形は手前にしない。両方とも手前の形は、過去問を手前とみなす
export function restoreCenterTabs(layout: CenterTabsLayout): CenterTabs {
  const past = layout.pastTabOpen === true;
  const settings = layout.settingsTabOpen === true;
  const active: CenterTabId | null =
    past && layout.pastTabActive === true ? "past" : settings && layout.settingsTabActive === true ? "settings" : null;
  return { past, settings, active };
}

// state.json に書く形
export function toLayout(state: CenterTabs): Required<CenterTabsLayout> {
  return {
    pastTabOpen: state.past,
    pastTabActive: state.active === "past",
    settingsTabOpen: state.settings,
    settingsTabActive: state.active === "settings",
  };
}

// Ctrl+W（⌘W）で閉じるもの：ファイルでないタブが手前ならそれ、そうでなければ手前のファイルのタブ（なければ何もしない）
export function closeTarget(state: CenterTabs, activePath: string | null): CenterTabId | string | null {
  return state.active ?? activePath;
}

// Ctrl+S（⌘S）：ファイルでないタブが手前のときは何もしない
export function saveIgnored(state: CenterTabs): boolean {
  return state.active !== null;
}
