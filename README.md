# AtCoder Studio

AtCoder の問題を Rust・C++・Python で解くための macOS 向けデスクトップ IDE です。問題の取得からサンプルテスト、デバッグ、提出までをひとつのウィンドウで完結できます。

通信する機能（問題の取得・ログイン・提出など）を取り除いた「AtCoder Studio for local」（ローカル版）もあります。準備が済めば、ネットワークにつながっていなくても使えます（[違いと使い方](docs/usage.md#ローカル版通信しない版)）。

> [!IMPORTANT]
> 本アプリは AtCoder の非公式ツールです。AtCoder 株式会社とは一切関係ありません。
>
> - 提出機能の利用は自己責任で行ってください。故意または重大な過失がある場合を除き、製作者は責任を負いません。
> - コンテストに参加する際は、生成 AI の利用に関するルールを含め、該当コンテストの規程を必ず遵守してください。

- [主な機能](#主な機能)
- [動作環境・必要なもの](#動作環境必要なもの)
- [インストール方法](#インストール方法)
- [使い方](#使い方)
- [開発について](#開発について)
- [ライセンス](#ライセンス)

## 主な機能

### 問題の準備

- コンテスト ID を入力するだけで、全問題のフォルダ（サンプル・雛形入り）をまとめて作成できます。開始前のコンテストは予約しておくと、開始と同時に作成します。
- 問題文は数式・画像付きでウィンドウ内に表示されます。問題ごとに、問題文を出していた時間（AC まで）も出ます。
- 問題文の入力形式から、入力を読み込むコード（Rust は proconio の `input!`、C++ は `cin`、Python は `input()`）を自動生成できます。

### テスト

- サンプルテストの判定（AC・WA・RE・TLE・MLE・OLE・CE）
- 生成器と愚直解を用いたランダムテスト（問題文の入力の形式から作った生成器と愚直解の雛形を、問題のフォルダに最初から置きます）
- インタラクティブ問題の対話テスト
- 計算量の見当：生成器で入力の大きさを変えながら解答の時間を測り、伸び方（N²くらい、など）と最大の大きさでの時間を表とグラフで出します
- 実行の可視化（kp。kpc 0.1.6 以上）：行ごとの実行回数をエディタに色で出したり、`watch` と書いた変数の値の移り変わりを、列・表・グラフ・木などの形で 1 つずつ見たりできます
- 入力と期待出力を貼り付けて、テストケースを足すこともできます。
- グラフの問題の入力を、頂点と辺の図で見られます（ドラッグ・拡大・根付き木・連結成分の色分け）。

### エディタ

- CodeMirror 6 をベースに、rust-analyzer・clangd・basedpyright による補完・診断・定義ジャンプに対応しています（コード整形は Rust・C++ と、ruff を入れたときの Python）。
- 言語ごとのスニペット登録も可能です。
- サイドバーの「ライブラリ」で、自作のライブラリ（C++ は AC Library も）を言語ごとに一覧・検索でき、`#include`・`use`・`import` の行をボタンで入れられます（Rust は `Cargo.toml` の依存も足せます）。

### デバッグ

- ブレークポイント、ステップ実行、変数・ウォッチ式の表示に対応しています。
- Rust・C++・kp は Apple の `lldb-dap`、Python は `debugpy` を使用します。
- Rust の panic、C++ の例外や `abort`、Python の未処理例外で自動的に停止します。

### 提出とコンテスト

- **提出**：開催中のコンテストであれば、IDE から直接提出して結果の判定をリアルタイムで追跡できます。ログインは IDE 内の専用ウィンドウで行うため、パスワードが IDE に直接渡ることはありません。
- **コンテストの状況**：サイドバーの「コンテスト」から、問題ごとの AC 状況に加えて、順位・予想パフォーマンス・各問題の予想 diff（いずれも近似値）も確認できます。
- **バーチャル参加**：終わったコンテストを本番と同じ長さで解き、当時の順位表に当てはめた順位と予想パフォーマンスを確認できます（提出はブラウザから行います）。
- **追跡**：右下の「追跡」では、設定に登録したユーザー（ライバルなど）の順位と問題ごとの AC 状況を、順位の順に並べて、追跡している人の中での順位とともに確認できます。
- **残り時間と通知**：ツールバーにコンテストの残り時間を表示し、ジャッジ結果の確定やコンテストの開始を macOS の通知でお知らせすることもできます（設定で有効にします）。

### 過去問

- ABC・ARC・AGC・AWC・JOI の過去問を表で一覧でき、各問題の難易度（diff）と自分の AC 状況を色で確認できます（JOI は一次予選・本選・春合宿などに分けて表示します。JOI には diff がありません）。「AC していない」「解説 AC」などの状況や diff の範囲（例：1400〜1600）で、表を絞り込めます。
- 問題ごとに「自力」「解説」を記録しておくと、解説を見て AC した問題を色で見分けられます。問題ごとにメモ（解き方の要点など）を書いて、サイドバーで見返せます。「解説」と記録した問題は一覧にまとめて、付けた日・問題・diff の順に並べ替えて見返せます。
- 解き直したい問題に印を付けて一覧にしたり、前の解答を退避して白紙から解き直したりもできます。
- データは [AtCoder Problems](https://kenkoooo.com/atcoder/) から取得します。

### 対応言語

| 言語 | 手元の環境 | 提出時の言語 |
|---|---|---|
| Rust | rustup の Rust | 「Rust」で始まるもの |
| C++ | Homebrew の GCC（`g++-15`。新しい版でも動きます） | C++23 (GCC 15.2.0) |
| Python | CPython 3.13 または PyPy 3.11 | Python (CPython 3.13.7) / Python (PyPy 3.11-v7.3.20) |
| kp（競プロ専用言語） | [kpc](https://github.com/ishigaki892/kpc)（変換器。IDE には含まれないので、別に用意して `settings.json` の `kp.kpc` に指定します） と Homebrew の GCC | C++23 (GCC 15.2.0)（kpc が変換した C++） |

## 動作環境・必要なもの

動作確認環境：macOS 26.6.2（Apple Silicon）

使用する言語に合わせて、事前に以下の環境をご用意ください。

| 用途 | 必要なもの | 入れ方 |
|---|---|---|
| Rust | rustup でインストールした Rust | [rustup](https://rustup.rs) |
| C++ | Homebrew の GCC（`g++-15`。ない場合は `g++-16` などの新しい版を使います） | `brew install gcc@15` |
| Python | Homebrew の Python（CPython 3.13 または PyPy 3.11） | `brew install python@3.13`（PyPy の場合は `brew install pypy3.11`） |
| Python のコード補完等 | basedpyright | `brew install basedpyright` |
| Python の整形 | ruff | `brew install ruff` |
| デバッグおよび C++ の補完 | Xcode Command Line Tools（`lldb-dap` および `clangd` が含まれています） | `xcode-select --install`（未導入の場合は、IDE が実行を案内します） |

- **Rust**：ジャッジ環境と同じ rustc 1.89.0 を rustup の既定に設定しておくと、手元とジャッジの差異を抑えられます（現在の既定は `rustup toolchain list` の `(active, default)` 行で確認できます）。
- **C++**：Apple 製の clang は `#include <bits/stdc++.h>` に対応していないため使用できません。
- **AC Library（C++）**：利用する場合は、ジャッジと同じバージョン 1.6 を [atcoder/ac-library](https://github.com/atcoder/ac-library) からダウンロードし、アプリフォルダ内の `libraries/ac-library/atcoder/` に配置してください（詳細は [C++](docs/usage.md#c) を参照）。
- **Python のデバッグ**：デバッグに使用する `debugpy` は、初めてデバッグを実行する際に IDE がインストール方法を案内します。

## インストール方法

[Releases](https://github.com/ishigaki892/AtCoder-Studio/releases) から `.dmg` ファイルをダウンロードするのが最も手軽です。`.dmg` は Apple Silicon 用のみ提供されているため、Intel Mac の場合は[ソースからビルド](#ソースからビルドする場合)してください。

### .dmg からインストールする場合

`.dmg` は 2 種類あります。迷ったら通常版を選んでください。別々のアプリなので、両方を入れることもできます。

| | 通常版 | ローカル版 |
|---|---|---|
| ファイル | `AtCoder.Studio_<バージョン>_aarch64.dmg` | `AtCoder.Studio.for.local_<バージョン>_aarch64.dmg` |
| アプリの名前 | AtCoder Studio | AtCoder Studio for local |
| 問題の取得・ログイン・提出・過去問の表 | あり | なし（フォルダは手で作り、提出はコードをコピーしてブラウザで行います） |
| ネットワーク | 必要 | 準備のときだけ必要（言語の環境を入れるときと、Rust のクレートを `cargo fetch` で取得するとき。[準備](docs/usage.md#準備)） |

以下は通常版の手順です。ローカル版では、「AtCoder Studio」を「AtCoder Studio for local」に読み替えてください（コマンドの中のアプリの名前も同じです）。

1. Releases から使う方の `.dmg` をダウンロードして開きます。
2. 表示されたウィンドウで、AtCoder Studio を「Applications」フォルダにドラッグ＆ドロップします。
3. Finder の「アプリケーション」から AtCoder Studio を起動します。

#### 初回起動時にブロックされたとき

本アプリは Developer ID による正式な署名や Apple の公証を受けておらず（アドホック署名のみ）、初回起動時に macOS によってブロックされることがあります。その場合は、次のどちらかを行ってください。

- 「完了」をクリックした後、「システム設定」>「プライバシーとセキュリティ」を開き、下部にある「このまま開く」をクリックして再度起動する。
- ターミナルで次のコマンドを実行して quarantine 属性を削除してから開く。

  ```sh
  xattr -dr com.apple.quarantine "/Applications/AtCoder Studio.app"
  ```

#### アップデート時の手順

1. AtCoder Studio を終了（`⌘Q`）します。
2. `/Applications/AtCoder Studio.app` を削除します。
3. 新しい `.dmg` を用いて、インストールの手順 2〜3 を行います。

設定・履歴・保存済み問題のデータは別フォルダに保持されるため、そのまま引き継がれます（[データの場所](docs/usage.md#データの場所)）。

### ソースからビルドする場合

ビルドには Node.js（`.nvmrc` で指定されたバージョン）、npm、および Rust が必要です。

1. リポジトリのルートディレクトリでビルドを実行します（約 3 分ほどかかります）。

   ```sh
   nvm use
   npm install
   npm run tauri build
   ```

2. 開発用アプリ（`npm run tauri dev`）を起動している場合は停止してください（同一の設定を使用するため同時起動はできません）。
3. ビルド成果物のアプリを `/Applications` にコピーします。

   ```sh
   cp -R "src-tauri/target/release/bundle/macos/AtCoder Studio.app" /Applications/
   ```

4. Finder の「アプリケーション」から AtCoder Studio を起動します。

新しいソースコードで再ビルドした際は、AtCoder Studio を終了して `/Applications/AtCoder Studio.app` を削除してから、手順 3 のコピーをやり直してください。

#### ローカル版をビルドする

ローカル版の「AtCoder Studio for local」は、次のようにビルドします。

```sh
nvm use
npm install
npm run tauri build -- --bundles app --config src-tauri/tauri.local.conf.json -- --no-default-features
cp -R "src-tauri/target/release/bundle/macos/AtCoder Studio for local.app" /Applications/
```

ビルドにはネットワークが必要です。再ビルドしたときは、先に `/Applications/AtCoder Studio for local.app` を削除してください。使い方と通常版との違いは[ローカル版](docs/usage.md#ローカル版通信しない版)を見てください。

## 使い方

1. **フォルダを開く**

   ファイル一覧の「フォルダを開く」（`⌘O`）から、問題を保存するディレクトリを選択します。

   初回起動時は「このフォルダを信頼しますか」と確認されるため、ご自身で作成したフォルダであれば「信頼する」を選択してください（信頼されていないフォルダではコードの実行操作が行えません）。

2. **コンテストの作成**

   ファイル一覧の上の「⤓」ボタンを押し、コンテスト ID（例：`abc480`）を入力して「作る」をクリックします。`abc480/abc480_a/` のような問題別フォルダが生成され、A 問題のファイルが開くと同時に右側に問題文が表示されます。

   C++ や Python で取り組む場合は、事前に設定画面（`⌘,`）の「問題文」タブで「問題を作るときの言語」を切り替えておいてください。開かれるファイルは、Rust なら `src/main.rs`、C++ なら `main.cpp`、Python なら `main.py` となります。

3. **解答とテスト**

   コードを記述したら「サンプルテスト」（`⇧⌘R`）を実行します。下部の「テスト結果」タブに、テストケースごとの判定結果が表示されます。

4. **コードの提出**

   開催中のコンテストであれば、右下の「提出結果」からログインし「提出」ボタンを押します。確認ダイアログで「提出する」を選択すると、提出後にジャッジ結果がリアルタイムで更新されます。

   コンテスト期間外の問題では、代わりに「コードをコピーして公式の提出ページを開く」機能を利用できます。

各機能の詳細な使い方は [docs/usage.md](docs/usage.md) をご覧ください。

## 開発について

- 公開リポジトリには、開発用のドキュメント（設計の記録・作業ログ・開発手順をまとめた `CLAUDE.md`）は含まれていません。`docs/` 配下に配置されているのは使い方ガイド（[docs/usage.md](docs/usage.md)）のみであるため、コード内のコメント等で言及されている他の `docs/` 内ファイルは一般には公開されていません。
- 開発用の主なコマンド：
  - `npm run tauri dev`（開発モードでの起動）
  - `npm run build`（フロントエンドの型チェックとビルド）
  - `src-tauri/` ディレクトリでの `cargo test`、`cargo clippy --all-targets`、`cargo fmt`（ローカル版は `cargo test`・`cargo clippy` に `--no-default-features` を付けます）
- Windows 環境には対応していません。
- 本ツールの開発には Claude Code が使用されています。

## ライセンス

[MIT ライセンス](LICENSE) です。依存ライブラリはそれぞれのライセンスに準拠します。

配布アプリに含まれるライブラリ一覧およびライセンス全文は `THIRD_PARTY_LICENSES.txt` に記載されています（Releases の `.dmg` と共に対象ファイルも同梱されています）。
