# SPEC T003 COMMANDS.md に実行環境の前提を書く

- タスクブランチ：`task/T003-env-prerequisites`
- 基点コミット：`821042b`
- 元の文書：なし（`tasks/HANDOFF.md` の「次のタスク候補」の「WSL で Web を検証する前提」と「PowerShell 5.1 の引数の注意」）

## 目的

T001 と T002 の実装・受け入れセッションは、次の 3 点でつまずいた。

- WSL で `web-test`・`web-harness` を動かす前提が、`tasks/COMMANDS.md` に書かれていない。
- WSL のシェルの起動方法が決まっていない。`wsl.exe bash -c` では `cargo` が PATH になく、`build:wasm` が失敗した。
- Windows PowerShell 5.1 からネイティブコマンドへ渡す引数で、`"` が落ちる。

環境を準備してよい範囲も決まっていない。T001 では、実装セッションが WSL に OS パッケージを入れた。

これらを COMMANDS.md に書き、各セッションが同じ手順で迷わず検証できるようにする。

## 設計

変更するのは `tasks/` の運用文書だけである。コード、テスト、`docs/` は変えない。文言は実装に委ねる。ただし、次の事実と規則は落とさずに書く。

### 1. PowerShell 5.1 の引数の注意（`tasks/COMMANDS.md` の冒頭）

冒頭の「特記がなければ…Windows の PowerShell で実行する」の直後に、次の内容を短く加える。

- Windows PowerShell 5.1 からネイティブコマンド（`git`、`wsl.exe` など）へ `"` を含む引数を渡すと、`"` が落ちる。
  - 例：`git grep -E '"start":[1-9]'` は、意図と違うパターンで検索する。
- `"` を含む引数を使うコマンドは、次のどちらかで実行する。
  - Git Bash で実行する。
  - PowerShell の `Select-String` などのコマンドレットで書き換える。
- `powershell -NoProfile -Command "..."` で包まない。バッククォートや `$` も解釈され、引数が変わる。

`tasks/roles/spec.md` の「SPEC の書き方」に、次の 1 項目を加える。

- `"` を含む引数のコマンドを SPEC に書くときは、実行するシェル（Git Bash など）を明記する。理由は COMMANDS.md を参照させる。

### 2. WSL での Web の検証（`tasks/COMMANDS.md` の「Studio Web」）

現在の 31 行目の注記を置き換える。31 行目は「WASM のビルドには…Windows に入っていなければ WSL で実行する（`rustup target add` は…行わない）」である。

- `web-test` と `web-harness` は、常に WSL（Ubuntu）で実行する。理由は次の 2 つ。
  - Windows の Rust には `wasm32-unknown-unknown` がない。
  - `tools/Studio/web/node_modules/` は WSL（Linux）向けに入っている。
- Windows 側では、`tools/Studio/web` で `npm ci` も `npm run` も実行しない。
- 起動はリポジトリのルートの PowerShell から行う。形は次のとおりにする。

  ```powershell
  wsl.exe --cd "$PWD\tools\Studio\web" bash -lc '<コマンド>'
  ```

  - `bash -lc`（ログインシェル）を使う。`~/.cargo/env` が読み込まれ、`cargo` が PATH に入る。`bash -c` では入らず、`build:wasm` が失敗する。
  - 作業ディレクトリは `--cd` で渡す。`'<コマンド>'` の中に `"` を入れずに済み、1 の注意に触れない。
- 表の `web-test`・`web-harness` の欄を、この形の実行できるコマンドにする。
  - `web-test`：`wsl.exe --cd "$PWD\tools\Studio\web" bash -lc 'npm run typecheck && npm test && npm run build'`
  - `web-harness`：`wsl.exe --cd "$PWD\tools\Studio\web" bash -lc 'npm run harness'`（`web-test` の後に実行する。`npm run build` の `dist/` を使う）
- `npm ci` の注記は残す。`node_modules/` がない場合か、`package-lock.json` が変わった場合だけ、上の形で WSL で実行する。
- 表の見出しの「（`tools/Studio/web` で実行）」は、上の形に合わせて直す。

### 3. 実行環境の準備（`tasks/COMMANDS.md` に新しい節）

「実行環境の準備」の節を設ける。置き場所は、最初のコマンド表の前か「全体確認」の前のどちらかにする（実装に委ねる）。この節は、実装セッションと受け入れセッションの両方が従う規則である。

**人が事前に用意するもの**（実装・受け入れセッションは入れない）

- WSL の Ubuntu
- WSL の Node.js（`tools/Studio/web/package.json` の `engines` を満たす版）と npm
- WSL の Rust と `wasm32-unknown-unknown` ターゲット（`rustup target add wasm32-unknown-unknown`）
- Playwright の Chromium が使う WSL の OS ライブラリー（`node_modules/.bin/playwright install-deps chromium`）
  - 内部で `sudo apt-get` を使い、パスワードを求める。そのため、人のいないセッションでは実行できない。
- Windows の Rust（`x86_64-pc-windows-msvc`）、.NET SDK、Git Bash

一般的な導入手順は `docs/studio-web.md` にある。COMMANDS.md からはそこへリンクし、同じ手順を書き写さない。

**実装・受け入れセッションが実行してよいもの**（これ以外の環境の変更は禁止する）

- `npm ci`：2 の条件を満たすときに限り、WSL で実行する。
- `node_modules/.bin/playwright install chromium`：WSL で実行する。`sudo` は使わない。対象は次の 2 つの場合に限る。
  - `web-harness` が Chromium の実行ファイルの欠落で起動に失敗した場合
  - Playwright のバージョンが変わった場合
- 実行したら記録する。実装セッションは DECISIONS に、受け入れセッションは ACCEPT に、コマンドと理由を書く。

**禁止するもの**

- `rustup target add`、`rustup toolchain install`
- `apt-get` など OS パッケージの導入
- `sudo` を使うコマンド
- `npm install`、グローバルなパッケージの導入

**前提が欠けているとき**

- 実装セッションは BLOCKED に記録して終了する。前提に依存しないステップがあれば、先に進める。
- 受け入れセッションは、差し戻しとして記録する。
- どちらも、欠けている前提と、人が実行すべきコマンドを書く。

### 4. 実装セッションの禁止事項（`tasks/roles/implement.md`）

「禁止事項」の「依存の追加（`rustup target add`、`npm install` を含む）」を直す。環境の準備は COMMANDS.md の「実行環境の準備」で許したものだけ、と分かる形にする。そこへのリンクを付ける。規則は COMMANDS.md に 1 か所だけ置き、implement.md には書き写さない。

## インターフェース

なし

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `tasks/COMMANDS.md` | 冒頭に PowerShell 5.1 の注意を加える。「Studio Web」の節を WSL での実行に書き換える。「実行環境の準備」の節を設ける |
| `tasks/roles/implement.md` | 「禁止事項」の依存の追加の行を、COMMANDS.md の「実行環境の準備」を参照する形に直す |
| `tasks/roles/spec.md` | 「SPEC の書き方」に、`"` を含むコマンドの実行シェルを明記する 1 項目を加える |
| `tasks/roles/accept.md` | 受け入れセッションの手順の確認に読む（変更しない）。COMMANDS.md の規則が受け入れにも適用されることと矛盾しないかを見る |
| `docs/studio-web.md` | 「準備とビルド」「WebHarness で検証する」の一般的な導入手順。COMMANDS.md からのリンク先にする（変更しない） |
| `tools/Studio/web/package.json` | `engines` と npm スクリプト（`pretest`・`prebuild` で `build:wasm` が走る）を確かめる（変更しない） |
| `tools/Studio/web/scripts/build-wasm.mjs` | `cargo` を PATH から起動することを確かめる（変更しない） |
| `tools/CheckDocLinks.ps1` | `doc-links` の本体。追加したリンクとアンカーの検査に使う（変更しない） |

## 変更範囲

- 変更してよい：`tasks/COMMANDS.md`、`tasks/roles/implement.md`、`tasks/roles/spec.md`、`tasks/active/T003-env-prerequisites/` の記録ファイル
- 新規作成してよい：なし

## 削除・一本化の対象

- `tasks/COMMANDS.md` の「Studio Web」の注記「WASM のビルドには…Windows に入っていなければ WSL で実行する（`rustup target add` は依存の追加にあたるので、実装セッションでは行わない）」。2 と 3 の記述に置き換え、同じ趣旨の文を残さない。
- `tasks/roles/implement.md` に、環境の準備の規則を書き写さない。COMMANDS.md の 1 か所にまとめる。

## 触らないもの

- `docs/` 以下（`docs/studio-web.md` の一般的な導入手順を含む）
- `tools/`、`src/`、`tests/`、`examples/`、`.github/`
- `tools/Studio/web/package.json`、`package-lock.json`、ビルドスクリプト
- `tasks/roles/accept.md`、`tasks/README.md`、`tasks/templates/`、`tasks/HANDOFF.md`、`AGENTS.md`
- WSL と Windows の環境。この SPEC の 3 で許したもの以外は入れない

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：なし
- 依存の追加：なし
- データの削除：なし
- テストの変更（削除・期待値の変更）：なし

## 制約

- COMMANDS.md のコマンドは、Windows PowerShell 5.1 でそのまま実行できる形にする。
- 規則は COMMANDS.md に 1 か所だけ置く。`docs/studio-web.md` の導入手順は書き写さず、リンクする。
- COMMANDS.md の既存の ID（`web-test`、`web-harness` など）の名前と、`full` の構成は変えない。

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | COMMANDS.md の冒頭近くに、PowerShell 5.1 の注意がある。内容は、`"` が落ちること、Git Bash か `Select-String` で回避すること、`powershell -Command` で包まないことの 3 点 | `tasks/COMMANDS.md` を読んで確認する |
| A2 | `tasks/roles/spec.md` の「SPEC の書き方」に、`"` を含むコマンドの実行シェルを明記する項目がある | `tasks/roles/spec.md` を読んで確認する |
| A3 | COMMANDS.md の `web-test`・`web-harness` の欄が、`wsl.exe --cd "$PWD\tools\Studio\web" bash -lc '...'` の形の実行できるコマンドになっている。`bash -lc` と `--cd` を使う理由と、Windows 側で npm を実行しないことが書かれている | `tasks/COMMANDS.md` を読んで確認する |
| A4 | A3 の `web-test` の欄のコマンドを、リポジトリのルートの Windows PowerShell 5.1 にそのまま貼って実行すると、終了コード 0 になる | `web-test`（COMMANDS.md の新しい欄を写して実行し、`$LASTEXITCODE` を見る） |
| A5 | A3 の `web-harness` の欄のコマンドを、A4 の後に同じように実行すると、終了コード 0 になる。`target/web-harness/runs/<runId>/` に成果物ができる | `web-harness` |
| A6 | COMMANDS.md に「実行環境の準備」の節がある。内容は 3 の 4 項目：人が用意するもの（`install-deps` が `sudo` を要するので人が行うことを含む）、セッションが実行してよいコマンドと記録先、禁止するもの、前提が欠けたときの扱い（実装は BLOCKED、受け入れは差し戻し） | `tasks/COMMANDS.md` を読んで確認する |
| A7 | 旧注記（「Windows に入っていなければ WSL で実行する」）が消えている。implement.md の禁止事項が、COMMANDS.md の「実行環境の準備」へリンクしている | Git Bash で `git grep -n "入っていなければ WSL" -- tasks/COMMANDS.md` が 0 行。`tasks/roles/implement.md` を読んで確認する |
| A8 | 変更が「変更範囲」のファイルに収まっている | `git diff --stat <基点コミット>..HEAD` |
| A9 | 最終確認がすべて合格する | `full` ＋ `web-harness` |

## 検証レベル

- 最終確認：`full` ＋ `web-harness`
  - `web-test` と `web-harness` は、このタスクで書き換えた COMMANDS.md の欄のとおりに実行する。
- 実機（`device`）：不要

## 実装ルール（このタスク固有）

- A4 と A5 では、COMMANDS.md に書いたコマンドを一字一句そのまま実行する。通らなければ、実行方法ではなく COMMANDS.md のほうを直す。
- 環境が SPEC の 3 の前提を満たさず失敗したときは、実行してよいコマンドで直せるかを確かめる。直せなければ BLOCKED にする。このタスク自体が 3 の規則の初回の適用になる。
