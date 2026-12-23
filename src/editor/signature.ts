// 引数のヒント（Phase 56。D-297）。表示と、`(`・`,` を打ったときの要求は、ライブラリ（@codemirror/lsp-client）のもの。
// ここでは、ライブラリにない次の 2 つを足す。
// - Esc で閉じる：ライブラリには閉じる操作がなく、状態も公開されていないので、拡張をいったん外して付け直す
// - 補完で関数を選んで `(` が入ったときにも出す（ライブラリは、打った文字だけを見る）
// ライブラリのキー（⇧⌘Space・⇧⌘↑・⇧⌘↓）は使わない。⇧⌘↑↓ が「先頭・末尾まで選択」と重なるため
import { Compartment, Prec, type Extension } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { LSPPlugin, showSignatureHelp, signatureHelp } from "@codemirror/lsp-client";

const signatures = signatureHelp({ keymap: false });
const compartment = new Compartment();

// 要求のすぐあとに文字を打つと、サーバーは「文書が変わった」（ContentModified）で断る。補完のあとは自動で要求するので、
// これはエラーとして出さない（次に `,` を打てば、また出る）。ほかの失敗と、名前の変更などの失敗は、今までどおり出す
const CONTENT_MODIFIED = -32801;
const reportError = LSPPlugin.prototype.reportError;
LSPPlugin.prototype.reportError = function (message, err) {
  if (message === "Signature request failed" && (err as { code?: unknown } | null)?.code === CONTENT_MODIFIED) {
    return;
  }
  reportError.call(this, message, err);
};

function closeSignature(view: EditorView): boolean {
  if (!view.dom.querySelector(".cm-lsp-signature-tooltip")) {
    return false;
  }
  view.dispatch({ effects: compartment.reconfigure([]) });
  view.dispatch({ effects: compartment.reconfigure(signatures) });
  return true;
}

// カーソルのところの引数のヒントを出す（⇧⌘Space）。言語サーバーにつながっていなければ何もしない
export function requestSignature(view: EditorView) {
  if (LSPPlugin.get(view)) {
    showSignatureHelp(view);
  }
}

const afterCompletion = EditorView.updateListener.of((update) => {
  let opened = false;
  for (const tr of update.transactions) {
    if (tr.isUserEvent("input.complete")) {
      tr.changes.iterChanges((_fromA, _toA, _fromB, _toB, inserted) => {
        opened ||= inserted.toString().includes("(");
      });
    }
  }
  if (opened) {
    // 更新の途中では要求しない
    setTimeout(() => requestSignature(update.view));
  }
});

export function signatureHints(): Extension {
  return [
    compartment.of(signatures),
    // 補完の一覧が出ていれば、そちらが先に閉じる（補完のキーのほうが優先）
    Prec.high(keymap.of([{ key: "Escape", run: closeSignature }])),
    afterCompletion,
  ];
}
