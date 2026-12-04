// 中央のファイルでないタブ（「過去問」Phase 24・「設定」Phase 26。元の版の D-242・D-246）の切り替え（src/editor/centerTabs.ts）のテスト。
// 動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  backToFiles,
  CENTER_TABS_CLOSED,
  closeCenterTab,
  closeTarget,
  openCenterTab,
  openCenterTabs,
  restoreCenterTabs,
  saveIgnored,
  toLayout,
} from "../src/editor/centerTabs.ts";

// AC24-11・AC26-08：タブの行き来
test("開くと手前。もう一方を開くと、前のものは開いたまま後ろ。ファイルを選ぶと両方後ろ", () => {
  const past = openCenterTab(CENTER_TABS_CLOSED, "past");
  assert.deepEqual(past, { past: true, settings: false, active: "past" });
  const both = openCenterTab(past, "settings");
  assert.deepEqual(both, { past: true, settings: true, active: "settings" });
  const files = backToFiles(both);
  assert.deepEqual(files, { past: true, settings: true, active: null });
  // 後ろのときは変えない（同じものを返す）
  assert.equal(backToFiles(files), files);
  assert.equal(backToFiles(CENTER_TABS_CLOSED), CENTER_TABS_CLOSED);
});

test("並びは「過去問」「設定」（決めたこと 2）", () => {
  assert.deepEqual(openCenterTabs(openCenterTab(openCenterTab(CENTER_TABS_CLOSED, "settings"), "past")), [
    "past",
    "settings",
  ]);
  assert.deepEqual(openCenterTabs(openCenterTab(CENTER_TABS_CLOSED, "settings")), ["settings"]);
  assert.deepEqual(openCenterTabs(CENTER_TABS_CLOSED), []);
});

test("閉じる：手前のものを閉じたらファイルのタブが手前。後ろのものを閉じても手前は変わらない", () => {
  const both = openCenterTab(openCenterTab(CENTER_TABS_CLOSED, "past"), "settings");
  assert.deepEqual(closeCenterTab(both, "settings"), { past: true, settings: false, active: null });
  assert.deepEqual(closeCenterTab(both, "past"), { past: false, settings: true, active: "settings" });
});

test("Ctrl+W は手前のタブを閉じ、Ctrl+S はファイルでないタブが手前のとき何もしない", () => {
  const settings = openCenterTab(CENTER_TABS_CLOSED, "settings");
  assert.equal(closeTarget(settings, "src/main.rs"), "settings");
  assert.equal(closeTarget(openCenterTab(CENTER_TABS_CLOSED, "past"), "src/main.rs"), "past");
  assert.equal(closeTarget(backToFiles(settings), "src/main.rs"), "src/main.rs");
  assert.equal(closeTarget(CENTER_TABS_CLOSED, null), null);
  assert.equal(saveIgnored(settings), true);
  assert.equal(saveIgnored(backToFiles(settings)), false);
  assert.equal(saveIgnored(CENTER_TABS_CLOSED), false);
});

test("state.json から戻す・書く（前の版の state.json には項目がない）", () => {
  assert.deepEqual(
    restoreCenterTabs({ pastTabOpen: true, pastTabActive: false, settingsTabOpen: true, settingsTabActive: true }),
    { past: true, settings: true, active: "settings" },
  );
  // Phase 24 の state.json（設定のタブの項目がない）
  assert.deepEqual(restoreCenterTabs({ pastTabOpen: true, pastTabActive: true }), {
    past: true,
    settings: false,
    active: "past",
  });
  // Phase 24 より前
  assert.deepEqual(restoreCenterTabs({}), CENTER_TABS_CLOSED);
  // 手前なのに開いていない形は、手前にしない
  assert.deepEqual(restoreCenterTabs({ pastTabOpen: false, pastTabActive: true, settingsTabOpen: false, settingsTabActive: true }), CENTER_TABS_CLOSED);
  // 両方とも手前の形（手で書いたなど）は、過去問を手前とみなす
  assert.deepEqual(
    restoreCenterTabs({ pastTabOpen: true, pastTabActive: true, settingsTabOpen: true, settingsTabActive: true }),
    { past: true, settings: true, active: "past" },
  );
  assert.deepEqual(toLayout({ past: true, settings: true, active: "settings" }), {
    pastTabOpen: true,
    pastTabActive: false,
    settingsTabOpen: true,
    settingsTabActive: true,
  });
});
