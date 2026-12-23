// 行を囲む関数・クラスなどと、for・if などのブロックを求める（先頭の行の固定。D-293）。
// 言語サーバーは使わない（信頼していないフォルダ・つなぐ前・Python でも働くように）。Rust・C++・Python は構文の木から、
// 木のない kp は波括弧の対応から求める
import { syntaxTree } from "@codemirror/language";
import type { EditorState, Text } from "@codemirror/state";
import type { SyntaxNode } from "@lezer/common";

// from は、関数・ブロックなどの始まり（先頭の行の中の位置）
export type Scope = { from: number; to: number };

const SCOPE_NODES = new Set([
  // Rust
  "FunctionItem", "ImplItem", "TraitItem", "ModItem", "StructItem", "EnumItem", "UnionItem",
  // C++・Python
  "FunctionDefinition", "ClassDefinition", "ClassSpecifier", "StructSpecifier", "UnionSpecifier", "EnumSpecifier",
  "NamespaceDefinition",
  // クロージャ・ラムダ式
  "ClosureExpression", "LambdaExpression",
  // 繰り返し・場合分け（Rust は …Expression、C++・Python は …Statement）
  "ForExpression", "WhileExpression", "LoopExpression", "IfExpression", "MatchExpression",
  "ForStatement", "ForRangeLoop", "WhileStatement", "DoStatement", "IfStatement", "SwitchStatement",
  "WithStatement", "TryStatement", "MatchStatement",
]);

// 1 つの節の中で、途中から別の枝になる語（else の中では、if の行でなく else の行を出す）
const BRANCH_WORDS = new Set(["else", "elif", "except", "finally"]);

// node の、pos を含む枝。枝に分かれていなければ全体
function branchAt(node: SyntaxNode, pos: number): Scope {
  const scope = { from: node.from, to: node.to };
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (BRANCH_WORDS.has(child.name)) {
      if (child.from > pos) {
        return { ...scope, to: child.from };
      }
      scope.from = child.from;
    }
  }
  return scope;
}

const isIf = (node: SyntaxNode | null) => node?.name === "IfExpression" || node?.name === "IfStatement";

// pos を含む範囲を、外側から順に返す
export function scopesAt(state: EditorState, pos: number, kp: boolean): Scope[] {
  if (kp) {
    return kpScopes(state.doc).filter((scope) => scope.from <= pos && pos < scope.to);
  }
  const result: Scope[] = [];
  let inner: SyntaxNode | null = null;
  for (let node = syntaxTree(state).resolveInner(pos, 1); ; ) {
    if (SCOPE_NODES.has(node.name)) {
      const scope = branchAt(node, pos);
      // else if の if は else の中の節なので、外側の枝（同じ行か、前の else if）は出さない
      if (!(isIf(node) && isIf(inner) && scope.from !== node.from)) {
        result.unshift(scope);
      }
    }
    inner = node;
    if (!node.parent) {
      return result;
    }
    node = node.parent;
  }
}

// 文書（変わらないもの）ごとに覚えておく。スクロールのたびに読み直さない
const cache = new WeakMap<Text, Scope[]>();

function kpScopes(doc: Text): Scope[] {
  let scopes = cache.get(doc);
  if (!scopes) {
    scopes = scanKp(doc.toString());
    cache.set(doc, scopes);
  }
  return scopes;
}

// 飛ばすもの（文字列・文字・行のコメント）、ブロックコメントの始まり、括弧、改行、語
const KP_HEADERS = new Set([
  "fn", "struct", "impl", "enum", "for", "while", "loop", "if", "else", "match", "testcases",
]);
const TOKEN = /"""[\s\S]*?(?:"""|$)|"(?:[^"\\\n]|\\.)*"?|'(?:[^'\\\n]|\\.)'|\/\/[^\n]*|\/\*|[(){}[\]\n]|[A-Za-z_]\w*/g;

// 関数・型・繰り返し・場合分けの行から、その波括弧が閉じるまで。from の小さい順（外側が先）
export function scanKp(text: string): Scope[] {
  const scopes: Scope[] = [];
  // 開いている波括弧。先頭の行を出すものなら、その範囲
  const braces: (Scope | null)[] = [];
  let parens = 0;
  let lineStart = 0;
  let header: number | null = null;
  const token = new RegExp(TOKEN);
  for (let match = token.exec(text); match; match = token.exec(text)) {
    const word = match[0];
    if (word === "/*") {
      token.lastIndex = blockCommentEnd(text, token.lastIndex);
    } else if (word === "\n") {
      lineStart = match.index + 1;
      // 引数などが次の行に続いている間は、まだ先頭
      if (parens === 0) {
        header = null;
      }
    } else if (word === "(" || word === "[") {
      parens += 1;
    } else if (word === ")" || word === "]") {
      parens = Math.max(0, parens - 1);
    } else if (word === "{") {
      const scope = header !== null && parens === 0 ? { from: header, to: text.length } : null;
      if (scope) {
        scopes.push(scope);
        header = null;
      }
      braces.push(scope);
    } else if (word === "}") {
      const scope = braces.pop();
      if (scope) {
        scope.to = match.index + 1;
      }
    } else if (parens === 0 && KP_HEADERS.has(word)) {
      header ??= lineStart;
    }
  }
  return scopes;
}

// 入れ子になるブロックコメントの終わり
function blockCommentEnd(text: string, start: number): number {
  const mark = /\/\*|\*\//g;
  mark.lastIndex = start;
  let depth = 1;
  for (let match = mark.exec(text); match; match = mark.exec(text)) {
    depth += match[0] === "/*" ? 1 : -1;
    if (depth === 0) {
      return mark.lastIndex;
    }
  }
  return text.length;
}
