// Discord のプロフィールの表示（D-303。Rust 側は src-tauri/src/discord.rs。通常版だけ）
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ONLINE } from "../edition";
import type { Language } from "./workspace";
import type { ProblemId } from "./problem";
import type { DiscordSettings } from "./state";

// waiting は、Discord につなごうとしている（起動していない間も）。failed は、Discord に断られたなど
export type DiscordStatus =
  | { state: "off" | "waiting" | "connected" }
  | { state: "failed"; message: string };

// 今の問題・言語・設定が変わるたびに Rust 側へ伝え、つながっているかを返す
export function useDiscord(
  settings: DiscordSettings,
  problem: ProblemId | null,
  language: Language | null,
): DiscordStatus {
  const [status, setStatus] = useState<DiscordStatus>({ state: "off" });
  const [listening, setListening] = useState(false);
  useEffect(() => {
    if (!ONLINE) {
      return;
    }
    let cancelled = false;
    let stop: (() => void) | null = null;
    void listen<DiscordStatus>("discord-status", (event) => setStatus(event.payload)).then((unlisten) => {
      if (cancelled) {
        unlisten();
        return;
      }
      stop = unlisten;
      // 受け取る用意ができてから伝える（初めの状態を取りこぼさない）
      setListening(true);
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, []);
  const contest = problem?.contest ?? null;
  const task = problem?.task ?? null;
  useEffect(() => {
    if (!ONLINE || !listening) {
      return;
    }
    invoke("update_discord", {
      problem: contest !== null && task !== null ? { contest, task } : null,
      language,
    }).catch((e) => setStatus({ state: "failed", message: String(e) }));
  }, [listening, contest, task, language, settings.enabled, settings.showProblem]);
  return status;
}
