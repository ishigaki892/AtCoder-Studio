// 問題文の欄の「ブラウザ」（D-304。Rust 側は src-tauri/src/browser.rs。通常版だけ）
import { invoke } from "@tauri-apps/api/core";

export type BrowserPage = { url: string; title: string; loading: boolean };
export type BrowserPlace = { x: number; y: number; width: number; height: number };

// 欄の場所に置く（初めてなら開く）。null なら隠す（ページは残る）
export function placeBrowser(place: BrowserPlace | null): Promise<BrowserPage> {
  return invoke("browser_place", { place });
}

// URL を開く。URL に見えない文字は Google で検索する
export function goBrowser(input: string): Promise<void> {
  return invoke("browser_go", { input });
}

export function actBrowser(action: "back" | "forward" | "reload"): Promise<void> {
  return invoke("browser_act", { action });
}

// 開いているページを、既定のブラウザで開く
export function openBrowserOutside(): Promise<void> {
  return invoke("browser_open_outside");
}
