import { test } from "node:test";
import assert from "node:assert/strict";
import { userSourceLabel, validAtcoderUser } from "../src/past/pastUser.ts";

// 偽の ID だけを使う
test("AtCoder の ID：英数字と _ で 16 文字まで。空は受け付ける（ログインの ID を使う）", () => {
  for (const ok of ["", "fake_user", "A1_b2", "x", "abcdefghijklmnop"]) {
    assert.equal(validAtcoderUser(ok), true, ok);
  }
  for (const bad of [
    "abcdefghijklmnopq",
    "fake\nuser",
    "fake\nuser\n",
    'fake"user',
    "fake\\user",
    "fake&from_second=0",
    "fake user",
    " fake_user",
    "fake-user",
    "ｆａｋｅ",
  ]) {
    assert.equal(validAtcoderUser(bad), false, JSON.stringify(bad));
  }
});

test("AC 状況に使った ID の出どころだけを出す（ID は出さない）", () => {
  assert.equal(userSourceLabel("settings"), "AC 状況：（設定の ID）");
  assert.equal(userSourceLabel("login"), "AC 状況：（ログインしているアカウント）");
  assert.match(userSourceLabel("none"), /^AC 状況：なし/);
});
