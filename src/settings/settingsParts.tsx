// 設定の画面の部品（Phase 26 で SettingsDialog.tsx から出した。元の版の D-246 の「部品は今の画面のものを使い回す」）。
// 設定1（SettingsDialog.tsx。窓に重ねる）と設定2（SettingsEditor.tsx。中央のタブ）の両方で使う。
// 中身は Phase 8〜24 の設定の画面のまま。設定2のために、キーの表・色の表を絞る引数と、文字の大きさを打ち終わってから当てる形を足した
import { useEffect, useMemo, useState } from "react";
import { COLOR_GROUPS, defaultColor, joinColor, splitColor } from "../appearance";
import {
  INTERPRETERS,
  PROBLEM_BUTTONS,
  type Interpreter,
  type LoadedKeyBinding,
  type PythonSettings,
  type SettingsUi,
} from "../ipc/state";
import { snippetsFile, type LoadedSnippets } from "../ipc/snippets";
import type { Language } from "../ipc/workspace";
import {
  openLibraryFolder,
  openPythonLibraryFolder,
  openRustLibraryFolder,
  openTemplatesFolder,
  rustLibraryDependency,
  templateFiles,
  type TemplateFiles,
} from "../ipc/scaffold";
import { copyText } from "../panels/copyText";
import {
  COMMAND_LABELS,
  COMMANDS,
  DEFAULT_KEY_BINDINGS,
  getKeyBindings,
  IS_MAC,
  keyLabel,
  type Command,
  type KeyBinding,
} from "../keybindings";
import { IS_WINDOWS } from "../panels/logLinks";
import { pythonSearchNote } from "./pythonNote";

// 言語ごとの、今読めているスニペットと、ファイルを読めなかったときの理由（D-187・D-213）
export type SnippetsViews = Record<Language, { loaded: LoadedSnippets | null; error: string | null }>;

export type Keys = Omit<KeyBinding, "command">;
// コマンドごとの割り当て。null は「なし」
export type Assigned = Record<Command, Keys | null>;

// 「表示」の「設定の画面」の選び肢（Phase 26。元の版の D-246。settings.json の値は dialog・editor のまま）
export const SETTINGS_UI_CHOICES: { value: SettingsUi; label: string }[] = [
  { value: "dialog", label: "設定1（窓に重ねる）" },
  { value: "editor", label: "設定2（中央のタブ。VS Code 風）" },
];

export const MIN_FONT_SIZE = 8;
export const MAX_FONT_SIZE = 32;

// macOS とメニューの決まったキー（割り当てると、そちらが先に動く・使えなくなる）。押しても届かないものもある。
// Windows（macOS 以外）は、Windows と編集・終了のメニューの決まったキー（Windows 移植の段階 1 C9）
const RESERVED = IS_MAC
  ? new Set(["⌘Q", "⌘H", "⌥⌘H", "⌘M", "⌘C", "⌘V", "⌘X", "⌘Z", "⇧⌘Z", "⌘A", "⌃⌘F"])
  : new Set(["Ctrl+Q", "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+A", "Alt+F4"]);
const OS_NAME = IS_MAC ? "macOS" : "Windows";
const MODIFIER_NAMES = IS_MAC ? "⌘・⌃・⌥" : "Ctrl・Alt";

// 今の割り当てを、コマンドごとの最初の 1 つにする（settings.json に同じコマンドが 2 つ以上あれば、先のもの）
export function currentAssigned(): Assigned {
  const assigned = {} as Assigned;
  for (const command of COMMANDS) {
    const binding = getKeyBindings().find((item) => item.command === command);
    assigned[command] = binding && binding.key !== "" ? toKeys(binding) : null;
  }
  return assigned;
}

function toKeys(binding: KeyBinding): Keys {
  return { key: binding.key, meta: binding.meta, ctrl: binding.ctrl, alt: binding.alt, shift: binding.shift };
}

export function defaultKeys(command: Command): Keys | null {
  const binding = DEFAULT_KEY_BINDINGS.find((item) => item.command === command);
  return binding ? toKeys(binding) : null;
}

export function sameKeys(a: Keys | null, b: Keys | null): boolean {
  return a === null || b === null ? a === b : keyLabel(a) === keyLabel(b);
}

// 割り当てられない理由。割り当てられるなら null
export function refusal(keys: Keys, command: Command, assigned: Assigned): string | null {
  const label = keyLabel(keys);
  if (RESERVED.has(label)) {
    return `${label} は ${OS_NAME} やメニューで使うキーなので、割り当てられません`;
  }
  const functionKey = /^f([1-9]|1[0-9]|20)$/.test(keys.key);
  if (!keys.meta && !keys.ctrl && !keys.alt && !functionKey) {
    return `${MODIFIER_NAMES} のどれかと一緒に押してください（F1〜F20 は、そのままでも使えます）`;
  }
  for (const other of COMMANDS) {
    if (other !== command && sameKeys(assigned[other], keys)) {
      return `${label} は「${COMMAND_LABELS[other]}」に割り当てられています`;
    }
  }
  return null;
}

// settings.json に書くキーの一覧（すべてのコマンド。「なし」は key を空にする）
export function bindingsOf(assigned: Assigned): LoadedKeyBinding[] {
  return COMMANDS.map((command) => {
    const keys = assigned[command];
    return keys ? { command, ...keys } : { command, key: "", meta: false, ctrl: false, alt: false, shift: false };
  });
}

// 問題文の欄の見出しに出すボタンを入れ切りする。並びは決まった順に揃えて書く（D-196）
export function toggleProblemButton(buttons: string[], name: string, on: boolean): string[] {
  const next = on ? [...buttons, name] : buttons.filter((b) => b !== name);
  return PROBLEM_BUTTONS.map((b) => b.name).filter((b) => next.includes(b));
}

export function KeysSection({
  assigned,
  capturing,
  onCapture,
  onSet,
  commands = COMMANDS,
}: {
  assigned: Assigned;
  capturing: Command | null;
  onCapture: (command: Command | null) => void;
  onSet: (command: Command, keys: Keys | null) => void;
  // 出すコマンド（設定2の検索で絞る。省けば全部）
  commands?: readonly Command[];
}) {
  return (
    <table className="settings-table">
      <tbody>
        {commands.map((command) => {
          const keys = assigned[command];
          const fallback = defaultKeys(command);
          return (
            <tr key={command}>
              <td className="settings-name">{COMMAND_LABELS[command]}</td>
              <td className="settings-key">
                {capturing === command ? (
                  <span className="settings-capturing">キーを押してください（Esc でやめる）</span>
                ) : keys ? (
                  <kbd>{keyLabel(keys)}</kbd>
                ) : (
                  <span className="settings-none">なし</span>
                )}
              </td>
              <td className="settings-actions">
                <button
                  type="button"
                  className="settings-link"
                  onClick={() => onCapture(capturing === command ? null : command)}
                >
                  {capturing === command ? "やめる" : "変更"}
                </button>
                <button
                  type="button"
                  className="settings-link"
                  disabled={keys === null || capturing !== null}
                  onClick={() => onSet(command, null)}
                >
                  なし
                </button>
                <button
                  type="button"
                  className="settings-link"
                  disabled={sameKeys(keys, fallback) || capturing !== null}
                  onClick={() => onSet(command, fallback)}
                >
                  既定に戻す
                </button>
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function ColorsSection({
  colors,
  onSet,
  visible,
}: {
  colors: Record<string, string>;
  onSet: (name: string, value: string | null) => void;
  // 出す色の変数の名前（設定2の検索で絞る。省けば全部）。行のないまとまりは出さない
  visible?: Set<string>;
}) {
  // 既定の色は、開いている間は変わらないので、一度だけ読む
  const defaults = useMemo(
    () =>
      Object.fromEntries(
        COLOR_GROUPS.flatMap((group) => group.items.map((item) => [item.name, defaultColor(item.name)])),
      ),
    [],
  );
  return (
    <div>
      {COLOR_GROUPS.map((group) => {
        const items = visible ? group.items.filter((item) => visible.has(item.name)) : group.items;
        if (items.length === 0) {
          return null;
        }
        return (
          <section key={group.title} className="settings-group">
            <h3>{group.title}</h3>
            <table className="settings-table">
              <tbody>
                {items.map((item) => {
                  // settings.json に手で書いた読めない色は、既定の色として見せる
                  const written = colors[item.name];
                  const value = written !== undefined && splitColor(written) ? written : defaults[item.name];
                  const parts = splitColor(value) ?? { hex: "#000000", alpha: 100 };
                  return (
                    <tr key={item.name}>
                      <td className="settings-name" title={item.name}>
                        {item.label}
                      </td>
                      <td className="settings-color">
                        <span
                          className="settings-swatch"
                          style={{ backgroundImage: `linear-gradient(${value}, ${value})` }}
                        />
                        <input
                          type="color"
                          aria-label={`${item.label}の色`}
                          value={parts.hex}
                          onChange={(event) => onSet(item.name, joinColor(event.target.value, parts.alpha))}
                        />
                        <input
                          type="range"
                          min={0}
                          max={100}
                          aria-label={`${item.label}の濃さ`}
                          value={parts.alpha}
                          onChange={(event) => onSet(item.name, joinColor(parts.hex, Number(event.target.value)))}
                        />
                        <span className="settings-alpha">{parts.alpha}%</span>
                      </td>
                      <td className="settings-actions">
                        <button
                          type="button"
                          className="settings-link"
                          disabled={colors[item.name] === undefined}
                          onClick={() => onSet(item.name, null)}
                        >
                          既定に戻す
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </section>
        );
      })}
    </div>
  );
}

// 色を変える。既定と同じ色は書かない（colors には変えたものだけを書く）。value が null なら既定に戻す
export function withColor(colors: Record<string, string>, name: string, value: string | null): Record<string, string> {
  const next = { ...colors };
  const base = splitColor(defaultColor(name));
  const parts = value === null ? null : splitColor(value);
  if (value === null || (base && parts && base.hex === parts.hex && base.alpha === parts.alpha)) {
    delete next[name];
  } else {
    next[name] = value;
  }
  return next;
}

// Python（Phase 19 作業 3。D-221）：手元で使う処理系。処理系のパスは settings.json で書く
export function PythonSection({
  python,
  interpreter,
  onChange,
}: {
  python: PythonSettings;
  interpreter: Interpreter;
  onChange: (next: Interpreter) => void;
}) {
  const path = interpreter === "cpython" ? python.cpython : python.pypy;
  return (
    <div className="settings-view">
      <label className="settings-check">
        処理系
        <select
          className="settings-select"
          value={interpreter}
          onChange={(event) => onChange(event.target.value as Interpreter)}
        >
          {INTERPRETERS.map(({ value, label }) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </label>
      <p className="settings-note">
        main.py の実行・テストに使います。ジャッジの「Python (CPython 3.13.7)」「Python (PyPy 3.11-v7.3.20)」に合わせてください。
        {path
          ? `処理系のパス：${path}（settings.json で書いたもの）。`
          : pythonSearchNote(IS_WINDOWS)}
      </p>
    </div>
  );
}

// スニペット（Phase 13 作業 2。D-187）：言語ごとの、今読めているものの一覧と、ファイルを開く・VS Code から取り込む（D-213）
export function SnippetsSection({
  language,
  label,
  snippets,
  onOpen,
  onImport,
}: {
  language: Language;
  label: string;
  snippets: { loaded: LoadedSnippets | null; error: string | null };
  onOpen: () => void;
  onImport: () => Promise<void>;
}) {
  const [importing, setImporting] = useState(false);
  const list = [...(snippets.loaded?.snippets ?? [])].sort((a, b) =>
    a.prefixes[0].localeCompare(b.prefixes[0], "ja"),
  );
  const problems = snippets.loaded?.problems ?? [];
  return (
    <div className="settings-snippets">
      <div className="settings-actions-row">
        <span className="settings-name">
          {label}（{snippetsFile(language)}）：{list.length} 件
        </span>
        <button type="button" className="settings-link" onClick={onOpen}>
          ファイルを開く
        </button>
        <button
          type="button"
          className="settings-link"
          disabled={importing}
          onClick={() => {
            setImporting(true);
            void onImport().finally(() => setImporting(false));
          }}
        >
          VS Code から取り込む
        </button>
      </div>
      {snippets.error && <p className="settings-warning">{snippets.error}</p>}
      {problems.length > 0 && <p className="settings-warning">読めない項目：{problems.join("、")}</p>}
      {list.length > 0 && (
        <table className="settings-table">
          <tbody>
            {list.map((item) => (
              <tr key={item.name}>
                <td className="settings-snippet-prefix">{item.prefixes.join("、")}</td>
                <td className="settings-name">{item.description ?? item.name}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

// テンプレート（Phase 13 作業 3。D-188）：雛形のファイルの説明とあるかどうか、フォルダを開く。
// Finder（Windows はエクスプローラー）から戻ったときに、あるかどうかを確かめ直す
export function TemplatesSection({ onError }: { onError: (message: string) => void }) {
  const [files, setFiles] = useState<TemplateFiles | null>(null);
  // Rust の自作のライブラリの、写して使う依存の行（Phase 29。AC29-01）
  const [rustLine, setRustLine] = useState("");
  const [rustCopied, setRustCopied] = useState(false);
  useEffect(() => {
    rustLibraryDependency()
      .then(setRustLine)
      .catch((e) => onError(String(e)));
  }, []);
  useEffect(() => {
    const refresh = () => {
      templateFiles()
        .then(setFiles)
        .catch((e) => onError(String(e)));
    };
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, []);
  const state = (present: boolean | undefined) =>
    present === undefined ? "" : present ? "あり" : "なし（IDE の最小の雛形を使います）";
  return (
    <div className="settings-view">
      <div className="settings-actions-row">
        <span className="settings-name">templates/</span>
        <button
          type="button"
          className="settings-link"
          onClick={() => openTemplatesFolder().catch((e) => onError(String(e)))}
        >
          テンプレートのフォルダを開く
        </button>
      </div>
      <p className="settings-note">
        「コンテストを作る」「この問題を作る」で作る問題の中身になります。アプリのフォルダの templates/ に次のファイルを置きます（フォルダがなければ、開くときに作ります）。
      </p>
      <table className="settings-table">
        <tbody>
          <tr>
            <td className="settings-snippet-prefix">main.rs</td>
            <td className="settings-name">src/main.rs の中身</td>
            <td className="settings-name">{state(files?.mainRs)}</td>
          </tr>
          <tr>
            <td className="settings-snippet-prefix">dependencies.toml</td>
            <td className="settings-name">Cargo.toml の [dependencies] の中身</td>
            <td className="settings-name">{state(files?.dependencies)}</td>
          </tr>
          <tr>
            <td className="settings-snippet-prefix">main.cpp</td>
            <td className="settings-name">C++ の main.cpp の中身</td>
            <td className="settings-name">{state(files?.mainCpp)}</td>
          </tr>
          <tr>
            <td className="settings-snippet-prefix">main.py</td>
            <td className="settings-name">Python の main.py の中身</td>
            <td className="settings-name">{state(files?.mainPy)}</td>
          </tr>
        </tbody>
      </table>
      <div className="settings-actions-row">
        <span className="settings-name">libraries/cpp/</span>
        <button
          type="button"
          className="settings-link"
          onClick={() => openLibraryFolder().catch((e) => onError(String(e)))}
        >
          ライブラリのフォルダを開く
        </button>
      </div>
      <p className="settings-note">
        C++ の自作のライブラリ（ヘッダー）を置きます。main.cpp で <code>#include "seg.hpp"</code> のように読めば、ビルドと言語機能はここを探し、提出と「コードをコピー」では中身を展開した 1 つのファイルにします（フォルダがなければ、開くときに作ります）。
      </p>
      <div className="settings-actions-row">
        <span className="settings-name">libraries/rust/</span>
        <button
          type="button"
          className="settings-link"
          onClick={() => openRustLibraryFolder().catch((e) => onError(String(e)))}
        >
          ライブラリのフォルダを開く（Rust）
        </button>
      </div>
      <p className="settings-note">
        Rust の自作のライブラリのクレートを置きます（例：このフォルダで <code>cargo new --lib mylib</code>）。問題の Cargo.toml の [dependencies]
        に次の行を写して（mylib は自分のクレートの名前に）、main で <code>use mylib::…</code> のように使えば、提出と「コードをコピー」では、使っているライブラリを
        main.rs の後ろに展開した 1 つのファイルにします。提出の前に、展開したものがビルドできるかを確かめます（フォルダがなければ、開くときに作ります）。
      </p>
      {rustLine && (
        <div className="settings-actions-row">
          <code className="settings-snippet-prefix">{rustLine}</code>
          <button
            type="button"
            className="settings-link"
            onClick={() => {
              copyText(rustLine)
                .then((ok) => {
                  if (ok) {
                    setRustCopied(true);
                    window.setTimeout(() => setRustCopied(false), 1500);
                  } else {
                    onError("クリップボードに入れられませんでした");
                  }
                })
                .catch((e) => onError(String(e)));
            }}
          >
            {rustCopied ? "コピーしました" : "行をコピー"}
          </button>
        </div>
      )}
      <div className="settings-actions-row">
        <span className="settings-name">libraries/python/</span>
        <button
          type="button"
          className="settings-link"
          onClick={() => openPythonLibraryFolder().catch((e) => onError(String(e)))}
        >
          ライブラリのフォルダを開く（Python）
        </button>
      </div>
      <p className="settings-note">
        Python の自作のモジュールを置きます（例：<code>mylib.py</code>、<code>mylib/__init__.py</code>）。main.py で <code>import mylib</code>{" "}
        のように読めば、手元の実行・デバッグと言語機能はここを探し（main.py の隣の次）、提出と「コードをコピー」では、使っているモジュールを main.py
        の中に入れた 1 つのファイルにします（フォルダがなければ、開くときに作ります）。
      </p>
    </div>
  );
}

// 文字の大きさの欄。打っている途中の数（範囲の外・空）は、当てずに欄にだけ残す。欄を離れたら、今の大きさに戻す。
// live が false（設定2）のときは、打っている途中は当てず、欄を離れたとき・Enter のときに当てる（元の版の「文字・数は打ち終わってから」）
export function SizeField({
  label,
  size,
  onChange,
  live = true,
}: {
  label: string;
  size: number;
  onChange: (size: number) => void;
  live?: boolean;
}) {
  const [text, setText] = useState(String(size));
  useEffect(() => setText(String(size)), [size]);
  const valid = (value: number) => Number.isInteger(value) && value >= MIN_FONT_SIZE && value <= MAX_FONT_SIZE;
  function commit() {
    const next = Number(text);
    if (!live && valid(next) && next !== size) {
      onChange(next);
    } else {
      setText(String(size));
    }
  }
  return (
    <div className="settings-size">
      <span className="settings-name">{label}</span>
      <button
        type="button"
        className="settings-step"
        aria-label={`${label}を小さく`}
        disabled={size <= MIN_FONT_SIZE}
        onClick={() => onChange(size - 1)}
      >
        −
      </button>
      <input
        type="number"
        min={MIN_FONT_SIZE}
        max={MAX_FONT_SIZE}
        step={1}
        aria-label={label}
        value={text}
        onChange={(event) => {
          setText(event.target.value);
          const next = Number(event.target.value);
          if (live && valid(next)) {
            onChange(next);
          }
        }}
        onKeyDown={(event) => {
          if (!live && event.key === "Enter") {
            commit();
          }
        }}
        onBlur={commit}
      />
      <button
        type="button"
        className="settings-step"
        aria-label={`${label}を大きく`}
        disabled={size >= MAX_FONT_SIZE}
        onClick={() => onChange(size + 1)}
      >
        ＋
      </button>
      <span className="settings-unit">
        px（{MIN_FONT_SIZE}〜{MAX_FONT_SIZE}）
      </span>
    </div>
  );
}
