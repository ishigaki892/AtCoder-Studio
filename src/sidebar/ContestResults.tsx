import { describePackage, type ContestCreated, type PackageResult } from "../ipc/scaffold";

// 「コンテストを作る」の結果（通常版の ContestCreator と、ローカル版の LocalContestCreator で使う）

// 問題ごとの結果の一覧
export function PackageResults({ results }: { results: PackageResult[] }) {
  return (
    <ul className="contest-creator-results">
      {results.map((result) => (
        <li key={result.task} className={result.error !== null ? "failed" : undefined}>
          <span className="contest-creator-task">{result.task}</span>
          {describePackage(result)}
        </li>
      ))}
    </ul>
  );
}

// 終わったときの 1 行
function summary(created: ContestCreated): string {
  const made = created.packages.filter((result) => result.error === null).length;
  const head = `${created.contest}：${created.total} 問のうち ${made} 問を作りました`;
  return created.stopped ? `${head}（途中で止めました）` : head;
}

// 作り終えたときの表示
export function ContestDone({ created }: { created: ContestCreated }) {
  return (
    <>
      <div className="contest-creator-status">{summary(created)}</div>
      {created.configCreated.length > 0 && (
        <div className="contest-creator-note">
          {created.configCreated.join("、")} を作りました
          {created.configCreated.some((file) => file.endsWith("config.toml")) && "（ビルドの置き場所を共有する）"}
        </div>
      )}
      <PackageResults results={created.packages} />
    </>
  );
}

// 作り終えたあとに開くファイル（作れた最初の問題の main。なければ null）
export function firstMain(created: ContestCreated): string | null {
  return created.packages.find((result) => result.error === null)?.main ?? null;
}
