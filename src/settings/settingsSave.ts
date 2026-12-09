// 設定2（VS Code 風の設定の画面。Phase 26。元の版の D-246。docs/windows-features-plan.md 8 章）の「変えたらすぐ保存」の並べ方と、
// 保存の結果のあとの動き。tests/settingsSave.test.ts で確かめるために、ここに置く（足す条件 a・b・c・d・e）
import type {
  Appearance,
  FollowSettings,
  Interpreter,
  LoadedKeyBinding,
  NotifySettings,
  PastSettings,
  ProblemSettings,
  SaveSettingsOutcome,
  SettingsUi,
  SubmitSettings,
} from "../ipc/state";
// node のテストからも読めるように、拡張子を付ける（tsconfig の allowImportingTsExtensions）
import { validAtcoderUser } from "../past/pastUser.ts";
import { distinctUsers, followProblem } from "../follow/followUsers.ts";

// 設定の画面で変える値の全部（save_settings に送るもの）
export type SettingsDraft = {
  bindings: LoadedKeyBinding[];
  appearance: Appearance;
  submit: SubmitSettings;
  notify: NotifySettings;
  problem: ProblemSettings;
  interpreter: Interpreter;
  past: PastSettings;
  // 追跡するユーザー（Phase 31）。画面の欄の打ちかけ（形の違う ID・31 人以上も入る）
  follow: FollowSettings;
};

// 変えるのが止まってから書くまでの時間（元の版の usage.md の「0.5 秒ほど」）
export const AUTO_SAVE_DELAY = 500;

export type Timers = {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
};

const REAL_TIMERS: Timers = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

export type SendResult<R> = { ok: true; value: R } | { ok: false; error: unknown };

export type AutoSaver<T> = {
  // 値が変わった：止まってから delay ののちに送る（前の待ちは取り消す）
  change(value: T): void;
  // 時計を待たずに送る（前の保存が終わっていれば、すぐ）
  saveNow(value: T): void;
  // 待っている値をすぐ送り、送り終わる（たまった値もなくなる）まで待つ
  flush(): Promise<void>;
  // 待っている値と、送っている間にたまった値を捨てる（送っているものは止めない）
  cancel(): void;
  // 送っているところか
  busy(): boolean;
};

// 保存は 1 つずつ（足す条件 a）。送っている間に変わったら、終わってから最後の値だけを送る（OS の確認が 2 回出ないように）
export function createAutoSaver<T, R>(options: {
  delay: number;
  send: (value: T) => Promise<R>;
  onDone: (value: T, result: SendResult<R>) => void;
  timers?: Timers;
}): AutoSaver<T> {
  const timers = options.timers ?? REAL_TIMERS;
  let timer: unknown = null;
  // 時計を待っている値
  let scheduled: { value: T } | null = null;
  // 前の保存が終わるのを待っている値
  let queued: { value: T } | null = null;
  let running = false;
  let idleWaiters: (() => void)[] = [];

  function clearTimer() {
    if (timer !== null) {
      timers.clear(timer);
      timer = null;
    }
  }

  function enqueue(value: T) {
    queued = { value };
    if (!running) {
      void pump();
    }
  }

  async function pump() {
    running = true;
    while (queued !== null) {
      const { value } = queued;
      queued = null;
      let result: SendResult<R>;
      try {
        result = { ok: true, value: await options.send(value) };
      } catch (error) {
        result = { ok: false, error };
      }
      options.onDone(value, result);
    }
    running = false;
    const waiters = idleWaiters;
    idleWaiters = [];
    for (const resolve of waiters) {
      resolve();
    }
  }

  return {
    change(value) {
      clearTimer();
      scheduled = { value };
      timer = timers.set(() => {
        timer = null;
        const next = scheduled;
        scheduled = null;
        if (next) {
          enqueue(next.value);
        }
      }, options.delay);
    },
    saveNow(value) {
      clearTimer();
      scheduled = null;
      enqueue(value);
    },
    flush() {
      clearTimer();
      if (scheduled) {
        const next = scheduled;
        scheduled = null;
        enqueue(next.value);
      }
      if (!running && queued === null) {
        return Promise.resolve();
      }
      return new Promise<void>((resolve) => idleWaiters.push(resolve));
    },
    cancel() {
      clearTimer();
      scheduled = null;
      queued = null;
    },
    busy() {
      return running;
    },
  };
}

// 追跡するユーザーの、保存するときの形（保存できなければ null。大文字と小文字だけが違うものは 1 つに。Phase 31 の決めたこと 11）
export function followToSave(follow: FollowSettings): FollowSettings | null {
  return followProblem(follow.follow) === null ? { follow: distinctUsers(follow.follow) } : null;
}

// save_settings に渡すもの。形の違う AtCoder の ID の打ちかけは送らない（atcoderProblems を省き、ファイルの値のままにする。足す条件 b）。
// 追跡するユーザーも同じ（standings を省く。Phase 31）
export function savePayload(
  draft: SettingsDraft,
): Omit<SettingsDraft, "past" | "follow"> & { atcoderProblems?: PastSettings; standings?: FollowSettings } {
  const { past, follow, ...rest } = draft;
  const standings = followToSave(follow);
  return {
    ...rest,
    ...(validAtcoderUser(past.user) ? { atcoderProblems: past } : {}),
    ...(standings === null ? {} : { standings }),
  };
}

export type AfterSave =
  // 書けた。applied を App に覚えさせる（形の違う ID は、ファイルの値のまま）
  | { kind: "saved"; applied: SettingsDraft }
  // OS の確認でキャンセルした。待っている保存を捨て、画面を draft にし、resave ならもう一度保存する（決めたこと 5）
  | { kind: "cancelled"; draft: SettingsDraft; resave: boolean; notice: string }
  // 外で変わっていた。待っている保存を捨て、読み直す（決めたこと 6）
  | { kind: "reload"; notice: string }
  // 書けなかった。画面の値はそのまま
  | { kind: "error"; notice: string };

// 同じ値か（オブジェクトの項目の順に依らない。配列は順も比べる）
export function sameValue(a: unknown, b: unknown): boolean {
  if (a === b) {
    return true;
  }
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) {
    return false;
  }
  if (Array.isArray(a) !== Array.isArray(b)) {
    return false;
  }
  const keysA = Object.keys(a).filter((key) => (a as Record<string, unknown>)[key] !== undefined);
  const keysB = Object.keys(b).filter((key) => (b as Record<string, unknown>)[key] !== undefined);
  return (
    keysA.length === keysB.length &&
    keysA.every((key) => sameValue((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key]))
  );
}

export const RELOADED_OUTSIDE = "settings.json が外で変わったので、読み直しました。必要なら、もう一度変えてください";

// 保存の結果のあと（足す条件 e）。sent は送った値、latest は画面の今の値、saved はファイルの値（App が覚えているもの）
export function afterSave(
  result: SendResult<SaveSettingsOutcome>,
  sent: SettingsDraft,
  latest: SettingsDraft,
  saved: SettingsDraft,
): AfterSave {
  if (!result.ok) {
    return { kind: "error", notice: String(result.error) };
  }
  switch (result.value) {
    case "saved":
      return {
        kind: "saved",
        applied: {
          ...sent,
          past: validAtcoderUser(sent.past.user) ? sent.past : saved.past,
          follow: followToSave(sent.follow) ?? saved.follow,
        },
      };
    case "cancelled": {
      const draft = { ...latest, submit: { ...latest.submit, confirmDialog: saved.submit.confirmDialog } };
      return {
        kind: "cancelled",
        draft,
        resave: !sameValue(draft, saved),
        notice: "確認のダイアログを省く設定にしなかったので、「提出の確認のダイアログを出す」を元に戻しました",
      };
    }
    case "changedOutside":
      return { kind: "reload", notice: RELOADED_OUTSIDE };
  }
}

// settings.json を読み直した・保存したときの合図の出どころ：外（窓に戻ったとき）・設定1・設定2
export type SettingsChangeSource = "outside" | "dialog" | "editor";

// 開いている画面（self）が読み直すときに出す知らせ。自分の保存では読み直さない（null。足す条件 d）
export function reloadNotice(source: SettingsChangeSource, self: "dialog" | "editor"): string | null {
  if (source === self) {
    return null;
  }
  if (source === "outside") {
    return RELOADED_OUTSIDE;
  }
  return source === "dialog"
    ? "設定1で保存したので、読み直しました"
    : "設定2で保存したので、読み直しました";
}

// Ctrl+,（⌘,）・メニュー・歯車で開く先（AC26-01）
export function settingsOpenTarget(ui: SettingsUi): "tab" | "dialog" {
  return ui === "editor" ? "tab" : "dialog";
}
