import type { StepAction } from "../ipc/debug";
import type { ButtonView, debugButtons } from "./runState";
import { withShortcut, type Command } from "../keybindings";

type Props = {
  test: ButtonView;
  // watch の変数の移り変わり（Phase 53。D-291）。対象が kp でなければ null（ボタンを出さない）
  trace: ButtonView | null;
  // ここにボタンのない処理（⌘R の実行・ランダムテストなど）が動いているか。動いていれば「停止」を出す
  stoppable: boolean;
  debug: ButtonView;
  // 「提出」（Phase 6。D-148 §2.2）。「デバッグ」の右に、少し間をあけて置く
  submit: ButtonView;
  // 有効な「提出」（ローカル版では「コードをコピー」）のツールチップ
  submitHint: string;
  // デバッグ中なら、「デバッグ」の代わりに並べるボタン（D-146 2.5）。デバッグしていなければ null
  debugging: ReturnType<typeof debugButtons> | null;
  // 有効なボタンのツールチップに出す実行の対象（例：「abc の a」）
  targetLabel: string | null;
  onTest: () => void;
  onTrace: () => void;
  onStop: () => void;
  onDebug: () => void;
  onDebugAction: (action: StepAction) => void;
  onDebugStop: () => void;
  onSubmit: () => void;
};

// 1 つのボタン。無効なときもツールチップが出るように、disabled ではなく aria-disabled にする（D-023）。
// ツールチップは title ではなく自前で描く。WebView の title のツールチップが、画面で出なかったため
// （docs/phase2/05-sample-test.md §6）。マウスを乗せたときと、キーボードで選んだときに出す
function RunButton({
  view,
  hint,
  onClick,
  className,
}: {
  view: ButtonView;
  hint: string | undefined;
  onClick: () => void;
  // 見た目を変えるときに足すクラス（「提出」は青）
  className?: string;
}) {
  const disabled = view.disabledReason !== null;
  const tip = view.disabledReason ?? hint;
  return (
    <span className="run-button-wrap" data-tip={tip}>
      <button
        type="button"
        className={`run-button ${className ?? ""}`}
        aria-disabled={disabled}
        aria-description={tip}
        onClick={() => {
          if (!disabled) {
            onClick();
          }
        }}
      >
        {view.label}
      </button>
    </span>
  );
}

// ボタンゾーンの「サンプルテスト」「デバッグ」「移り変わり」「提出」（D-100・D-146・D-291・D-148）。ほかは、コードの 1 行目の上に出す
// （editor/codeLens.ts。D-292）。通常の実行はキー（⌘R）だけ。
// デバッグ中は「デバッグ」の位置に、続行／一時停止・ステップオーバー・ステップイン・ステップアウト・停止を並べる
function RunButtons({
  test,
  trace,
  stoppable,
  debug,
  submit,
  submitHint,
  debugging,
  targetLabel,
  onTest,
  onTrace,
  onStop,
  onDebug,
  onDebugAction,
  onDebugStop,
  onSubmit,
}: Props) {
  // マウスを乗せたときの説明：ボタンの名前と今のキー（設定で変えたものに合わせる。D-245）と、実行の対象。
  // 実行中で「停止」になっているボタンは、停止のキーを出す。キーのないもの（移り変わり）は名前だけ
  const hint = (view: ButtonView, command: Command | null) => {
    const name =
      view.label === "停止" ? withShortcut("停止", "stop") : command ? withShortcut(view.label, command) : view.label;
    return targetLabel ? `${name}・実行の対象：${targetLabel}` : name;
  };
  return (
    <div className="run-buttons">
      {stoppable && (
        <RunButton view={{ label: "停止", disabledReason: null }} hint={withShortcut("停止", "stop")} onClick={onStop} />
      )}
      <RunButton view={test} hint={hint(test, "test")} onClick={onTest} />
      {debugging ? (
        <span className="debug-buttons" role="group" aria-label="デバッグの操作">
          <RunButton
            view={debugging.resume}
            hint={withShortcut(debugging.resume.action === "pause" ? "一時停止" : "続行", "debug")}
            onClick={() => onDebugAction(debugging.resume.action)}
          />
          <RunButton
            view={debugging.next}
            hint={withShortcut("ステップオーバー", "stepOver")}
            onClick={() => onDebugAction("next")}
          />
          <RunButton
            view={debugging.stepIn}
            hint={withShortcut("ステップイン", "stepIn")}
            onClick={() => onDebugAction("stepIn")}
          />
          <RunButton
            view={debugging.stepOut}
            hint={withShortcut("ステップアウト", "stepOut")}
            onClick={() => onDebugAction("stepOut")}
          />
          <RunButton view={debugging.stop} hint={withShortcut("デバッグを止める", "stop")} onClick={onDebugStop} />
        </span>
      ) : (
        <RunButton view={debug} hint={hint(debug, "debug")} onClick={onDebug} />
      )}
      {trace && (
        <RunButton
          view={trace}
          hint={`${hint(trace, null)}・input.txt で動かし、watch と書いた変数の値の移り変わりを見ます`}
          onClick={onTrace}
        />
      )}
      {/* プルダウンは付けない（D-016）。送る前に、サンプルテストと Rust 側の確認のダイアログで確かめる（D-162） */}
      <span className="submit-gap">
        <RunButton
          view={submit}
          hint={submitHint}
          onClick={onSubmit}
          className="submit-button"
        />
      </span>
    </div>
  );
}

export default RunButtons;
