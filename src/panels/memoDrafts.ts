// まだ保存していないメモの書きかけ（問題 ID → 中身）。メモの欄が画面から外れても、保存に失敗しても残し、
// 次に保存するとき・問題を切り替えるとき・アプリを終えるときに送る（E-7・E-8）
const drafts = new Map<string, string>();
// 送っている保存（1 つずつ送る。古い中身が後から書かれないように。B-9）
let inflight: Promise<void> = Promise.resolve();

export function setMemoDraft(id: string, memo: string) {
  drafts.set(id, memo);
}

export function memoDraftOf(id: string): string | undefined {
  return drafts.get(id);
}

export function unsavedMemos(): string[] {
  return [...drafts.keys()];
}

// 書きかけをすべて保存する。保存できたものだけを書きかけから外す。1 つでも失敗したら、理由を投げる
export function saveMemoDrafts(save: (id: string, memo: string) => Promise<void>): Promise<void> {
  const run = inflight.then(async () => {
    const errors: string[] = [];
    for (const [id, memo] of [...drafts]) {
      try {
        await save(id, memo);
        // 送っている間に書き足されたものは残す
        if (drafts.get(id) === memo) {
          drafts.delete(id);
        }
      } catch (e) {
        errors.push(`${id} のメモを保存できません：${String(e)}`);
      }
    }
    if (errors.length > 0) {
      throw new Error(errors.join("\n"));
    }
  });
  inflight = run.catch(() => {});
  return run;
}
