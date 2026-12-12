// 構文の色の決まり（01 §13.2 のシンタックスハイライトの推定値）。エディタの色分け（Editor.tsx）と
// ミニマップ（minimap.ts。D-279）で同じものを使う。色は tokens.css の変数の名前で持つ。
// 名前空間（use proconio::input の proconio、Vec::new の Vec など）は型と同じ色（D-192。VS Code の Dark Modern も同じ色）
import { tags, type Tag } from "@lezer/highlight";

export const SYNTAX_COLORS: { tag: Tag | readonly Tag[]; variable: string }[] = [
  { tag: tags.keyword, variable: "--syntax-keyword" },
  { tag: tags.definitionKeyword, variable: "--syntax-keyword-definition" },
  { tag: [tags.typeName, tags.className, tags.namespace], variable: "--syntax-type" },
  { tag: tags.number, variable: "--syntax-number" },
  { tag: [tags.lineComment, tags.blockComment], variable: "--syntax-comment" },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], variable: "--syntax-function" },
  { tag: tags.macroName, variable: "--syntax-macro" },
  { tag: [tags.string, tags.character], variable: "--syntax-string" },
  { tag: tags.variableName, variable: "--syntax-variable" },
];
