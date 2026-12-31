// 競プロ専用言語（kp）の色分け（Phase 50 作業 6。D-286）。文法は kpc の字句の規則（kpc_syntax の token.rs）に合わせ、
// 言語サーバー（kpc lsp）が後から付く。CodeMirror の古い形式（StreamLanguage）で、新しい依存は入れない

import { StreamLanguage, type StreamParser } from "@codemirror/language";

// 制御・宣言の語。read・testcases・memo は kp の専用の文、sample・gen・brute はテストの書き方
const KEYWORDS = new Set([
  "fn", "let", "const", "mut", "ref", "self", "if", "else", "match", "for", "in", "not", "while", "loop",
  "break", "continue", "return", "struct", "impl", "enum", "nonlocal", "global", "read", "testcases", "memo",
  "sample", "gen", "brute", "mod", "true", "false",
]);

// 型の名前。int1・line は読み取りの型（int1 は 1 を引いて読み、line は行を丸ごと読む）
const TYPES = new Set([
  "int", "int1", "i128", "float", "f80", "bool", "char", "str", "line", "mint", "dmint", "range", "deque",
  "set", "multiset", "ordset", "ordmultiset", "map", "hashmap", "hashset", "minheap", "maxheap", "option",
]);

// comment はブロックコメントの入れ子の深さ（0 なら外）
type KpState = { inTriple: boolean; comment: number };

const kpParser: StreamParser<KpState> = {
  name: "kp",
  startState: () => ({ inTriple: false, comment: 0 }),
  token(stream, state) {
    // 三重引用符（sample・gen の中身）は行をまたぐ
    if (state.inTriple) {
      while (!stream.eol()) {
        if (stream.match('"""')) {
          state.inTriple = false;
          break;
        }
        stream.next();
      }
      return "string";
    }
    // ブロックコメントは行をまたぎ、入れ子にできる
    if (state.comment > 0) {
      while (!stream.eol()) {
        if (stream.match("*/")) {
          state.comment -= 1;
          if (state.comment === 0) {
            break;
          }
        } else if (stream.match("/*")) {
          state.comment += 1;
        } else {
          stream.next();
        }
      }
      return "blockComment";
    }
    if (stream.eatSpace()) {
      return null;
    }
    if (stream.match("//")) {
      stream.skipToEnd();
      // 色の決まり（syntaxColors.ts）は lineComment・blockComment に付くので、その名前で返す
      return "lineComment";
    }
    if (stream.match("/*")) {
      state.comment = 1;
      return kpParser.token(stream, state);
    }
    if (stream.match('"""')) {
      state.inTriple = true;
      return kpParser.token(stream, state);
    }
    if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) {
      return "string";
    }
    if (stream.match(/^'(?:[^'\\]|\\.)'/)) {
      return "string";
    }
    if (stream.match(/^\d+(?:\.\d+)?/)) {
      return "number";
    }
    // watch は、行の先頭で、同じ行の次が変数の名前のときだけ、専用の文（kpc 0.1.6）。ほかでは、ふつうの名前
    if (stream.string.slice(0, stream.start).trim() === "" && stream.match(/^watch(?=[ \t]+[A-Za-z_])/)) {
      return "keyword";
    }
    if (stream.match(/^[A-Za-z_]\w*/)) {
      const word = stream.current();
      if (KEYWORDS.has(word)) {
        return "keyword";
      }
      if (TYPES.has(word)) {
        return "typeName";
      }
      // 呼び出し（名前のすぐ後に `(`）は関数として色を付ける
      return stream.peek() === "(" ? "variableName.function" : "variableName";
    }
    if (stream.match(/^(?:==|!=|<=|>=|->|=>|\+=|-=|\*=|\/=|\.\.=?|&&|\|\||[-+*/%<>=!&|^])/)) {
      return "operator";
    }
    stream.next();
    return null;
  },
  languageData: {
    commentTokens: { line: "//", block: { open: "/*", close: "*/" } },
  },
};

export const kpLanguage = StreamLanguage.define(kpParser);
