// 「テストケースを足す」の小さな純粋な関数（src/panels/addCase.ts）と、「サンプルを保存」の知らせ（src/panels/savedNotice.ts）の
// テスト（Phase 25 作業 1。D-243。AC25-02・05・06）。動かし方は logLinks.test.ts と同じ（node --test）
import { test } from "node:test";
import assert from "node:assert/strict";
import { CASE_TEXT_LIMIT, addCaseBlocked, describeAdded } from "../src/panels/addCase.ts";
import { describeSaved } from "../src/panels/savedNotice.ts";

const UNTRUSTED = "このフォルダを信頼していないので使えません";

test("「足す」を押せない理由：実行の状態などの理由が先、次に入力が空、次に大きさ", () => {
  // AC25-05：信頼していないなど、呼び出し側の理由はそのまま出す
  assert.equal(addCaseBlocked(UNTRUSTED, "1", "2"), UNTRUSTED);
  assert.equal(addCaseBlocked(UNTRUSTED, "", ""), UNTRUSTED);
  // 入力は空にできない。期待出力は空でよい（AC25-02）
  assert.equal(addCaseBlocked(null, "", "2"), "入力を貼り付けてください");
  assert.equal(addCaseBlocked(null, "1", ""), null);
  assert.equal(addCaseBlocked(null, "1\n", "2\n"), null);
});

test("「足す」を押せない理由：1 つの欄は、改行を直す前の UTF-8 のバイト数で 4 MiB まで", () => {
  assert.equal(CASE_TEXT_LIMIT, 4_194_304);
  const full = "a".repeat(CASE_TEXT_LIMIT);
  assert.equal(addCaseBlocked(null, full, full), null);
  assert.equal(
    addCaseBlocked(null, `${full}a`, ""),
    "入力が 4 MiB（4,194,304 バイト）を超えています",
  );
  assert.equal(
    addCaseBlocked(null, "1", `${full}a`),
    "期待出力が 4 MiB（4,194,304 バイト）を超えています",
  );
  // 文字の数ではなくバイト数（「あ」は 3 バイト）
  const kana = "あ".repeat(CASE_TEXT_LIMIT / 3 + 1);
  assert.notEqual(addCaseBlocked(null, kana, ""), null);
  // \r\n は直す前の 2 バイトで数える
  assert.notEqual(addCaseBlocked(null, "\r\n".repeat(CASE_TEXT_LIMIT / 2 + 1), ""), null);
});

test("足したあとの知らせ：フォルダと名前と、.out を作ったか", () => {
  assert.equal(
    describeAdded({ folder: "test", name: "sample-4", hasExpected: true }),
    "test に sample-4 を足しました（.in と .out）。続けて「サンプルテスト」を押してください",
  );
  assert.equal(
    describeAdded({ folder: "test\\main", name: "sample-1", hasExpected: false }),
    "test\\main に sample-1 を足しました（.in だけ。目視確認のケース）。続けて「サンプルテスト」を押してください",
  );
});

test("「サンプルを保存」の知らせ：問題のサンプルより大きい番号のケースは、自分で足したものならそのままでよいと知らせる（AC25-06）", () => {
  const notice = describeSaved({
    folder: "test",
    written: [],
    unchanged: ["sample-1.in", "sample-1.out"],
    skipped: [],
    leftover: ["sample-4.in", "sample-4.out"],
  });
  assert.equal(
    notice,
    "test に 0 件書きました。2 件は同じ内容なのでそのままです。" +
      "問題のサンプルより大きい番号の sample-4.in、sample-4.out があります（自分で足したケースなら、そのままで構いません）",
  );
  // 残りがなければ、その文は出さない
  assert.equal(
    describeSaved({ folder: "test", written: ["sample-1.in"], unchanged: [], skipped: [], leftover: [] }),
    "test に 1 件書きました",
  );
});
