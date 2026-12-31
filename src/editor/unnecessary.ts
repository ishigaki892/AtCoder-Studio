// 使っていないもの（kp の、呼ばれない関数の警告 T1001・使わない変数の警告 S1002）を薄く見せる（D-305）。.kp のタブだけ
//
// kpc lsp は、その診断に tags: [1]（Unnecessary）を付けて送る。@codemirror/lsp-client 6.3.0 の serverDiagnostics は
// tags を読まないので、同じ通知をここでも受け取る。false を返して、続きの serverDiagnostics にも渡す
import { StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, type DecorationSet } from "@codemirror/view";
import { LSPPlugin, type LSPClientExtension } from "@codemirror/lsp-client";
import { isKpPath } from "./language";

const UNNECESSARY = 1;

type Item = {
  range: { start: { line: number; character: number }; end: { line: number; character: number } };
  tags?: number[];
};

const setFaded = StateEffect.define<DecorationSet>();
const faded = Decoration.mark({ class: "cm-unnecessary" });

const fadedField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(decorations, tr) {
    let next = decorations.map(tr.changes);
    for (const effect of tr.effects) {
      if (effect.is(setFaded)) {
        next = effect.value;
      }
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});

export function fadeUnnecessary(): LSPClientExtension {
  return {
    notificationHandlers: {
      "textDocument/publishDiagnostics": (client, params: { uri: string; version?: number | null; diagnostics: Item[] }) => {
        const file = client.workspace.getFile(params.uri);
        const view = file?.getView();
        const plugin = view && LSPPlugin.get(view);
        if (!file || !view || !plugin || !isKpPath(params.uri)) {
          return false;
        }
        // 古い版の文書への診断は使わない（serverDiagnostics と同じ）
        if (params.version != null && params.version !== file.version) {
          return false;
        }
        const at = (position: Item["range"]["start"]) =>
          plugin.unsyncedChanges.mapPos(plugin.fromPosition(position, plugin.syncedDoc));
        const ranges = params.diagnostics
          .filter((item) => item.tags?.includes(UNNECESSARY))
          .map((item) => ({ from: at(item.range.start), to: at(item.range.end) }))
          .filter(({ from, to }) => from < to)
          .map(({ from, to }) => faded.range(from, to));
        view.dispatch({ effects: setFaded.of(Decoration.set(ranges, true)) });
        return false;
      },
    },
    editorExtension: fadedField,
  };
}
