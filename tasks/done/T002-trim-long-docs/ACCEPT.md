# ACCEPT <ID>

受け入れセッションが回ごとに追記する。

<!-- 書式
## 第 1 回（<日付>）

- 判定：合格 / 条件付き合格 / 差し戻し
- 対象：<基点コミット>..<HEAD のコミット>

### 受け入れ条件
| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | | |

### 範囲・禁止事項・整理・記録
- 範囲：
- 禁止事項：
- 整理：
- 記録：

### 指摘
- <条件付き合格の軽微な指摘。なければ「なし」>

### 修正指示（差し戻しのとき）
1. 対象：／期待する状態：／確認方法：
-->

## 第 1 回（2026-12-01）

- 判定：差し戻し
- 対象：ed23e23..4f0dbeb

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | `doc-links` が `all links resolve`、終了コード 0 |
| A2 | 合格 | OS の一時フォルダーに HEAD の worktree を作り、`docs/studio-cli.md` の `## テスト` を `## テスト手順` に変えて `doc-links` を実行した。`README.md: docs/studio-cli.md#テスト (missing anchor)` を出力し、終了コード 1。`git checkout` で戻して再実行すると `all links resolve`、終了コード 0。worktree は削除し、リポジトリの作業ツリーは変えていない |
| A3 | 合格 | SPEC の A3 の検索が 0 件（基点 ed23e23 の worktree では 9 件） |
| A4 | 合格 | Git Bash の `git grep -n -E '"(start\|end)":[1-9]\|(start\|end): [1-9]' -- docs README.md` が 0 行・終了コード 1（基点では 8 行）。Windows PowerShell 5.1 から同じ引数を渡すと `"` が落ち、基点でも 2 行しか数えないため、Bash で数えた |
| A5 | 合格 | `git grep -n -E '^- \[[ x]\]' -- docs` が 0 行・終了コード 1（基点では 13 行） |
| A6 | 合格 | `60 fps` は `docs/studio-architecture.md` の 120 行目の 1 件。`## 共通コアから得る解析・評価結果`（102 行目）の中で、`### 要素と本文の対応`（122 行目）の前 |
| A7 | 合格 | `development-roadmap.md` に残す 6 節と `## 公式 Studio の配布と構成` がある。`## 未実装の言語設計方針` 以降は基点と完全に一致する。`studio-vision.md` の `## Etched Saber で確認する制作の流れ` の見出しから項目 6 までも一致する（差分は 49 行目以降だけ） |
| A8 | 合格 | `git diff --name-only ed23e23..HEAD` は対象 5 文書、`tasks/COMMANDS.md`、`tools/CheckDocLinks.ps1`、T002 のタスクフォルダー、`tasks/HANDOFF.md`。`tasks/HANDOFF.md` は指示書セッションのコミット c04f538 での変更 |
| A9 | 合格 | `doc-links`、`core-test`（107 passed / 0 failed）、`core-lint`（fmt・clippy）、`studio-test`（83 passed / 0 failed）、`studio-lint`（fmt・clippy）、`web-test`（WSL で typecheck、`npm test` 49 pass / 0 fail、build）、`cs-build`（警告 0・エラー 0）、`interop`（`core-dll` の後に PASS）。すべて終了コード 0 |

### 範囲・禁止事項・整理・記録

- 範囲：変更ファイルは SPEC の「変更範囲」と新規作成の `tools/CheckDocLinks.ps1` に収まる。
- 禁止事項：テストの差分はない。`Cargo.toml`・`Cargo.lock`・`package.json`・`package-lock.json`・`*.csproj` の差分もない。公開インターフェースの変更は、SPEC の「インターフェース」に書かれたアンカーの改名・削除だけ。ただし**データの削除で 1 件の違反がある**。`docs/development-roadmap.md` の確認項目から、「リポジトリのルートで `cargo test --offline --locked` が通る。」が削除されている（8ca53fc）。この文は完了を記録する過去形の文ではなく、現在形の確認基準である。SPEC の「削除・一本化の対象」にも、設計 5. の削除例にもない。DECISIONS にも理由の記録がない。
- 整理：SPEC の削除・一本化の対象はすべて消えている。`paste-commands` の例は `## AI に状態を渡し、回答を貼り付ける` の末尾にあり、`target\studio-session.toml` を `restore` する形になっている。`tools/CheckDocLinks.ps1` に、デッドコード・デバッグ出力・`TODO` はない。余計なファイルの追加もない。ただし、改名した見出しへのリンクの表示名が古いまま 1 か所残っている（修正指示 2）。
- 記録：PROGRESS と REPORT のコミット（014afbb・53d24fd・a839657・b7dec1c・8ca53fc）は実態と一致する。BLOCKED はなし。D1（インラインコードを検査から外す）と D2（出力パスを `/` 区切りにする）は、設計 1. の「細部の整え方は実装に委ねる」の範囲内。REPORT の A4 にある「`\|` を含む PowerShell の検索で 0 行」は、PowerShell 5.1 で `"` が落ちるため、検索として成り立っていない。HEAD が 0 行であることは、上の Bash の検索で確認した。

### 指摘

- SPEC の A4 の検索は、Windows PowerShell 5.1 から実行すると `"` が落ちて正しく数えない（基点で 8 行ではなく 2 行になる）。SPEC は確定後に変えないので、今後の SPEC で `"` を含む `git grep` を書くときは、Git Bash での実行を指定するか、`Select-String` を使うこと（HANDOFF に記載）。

### 修正指示（差し戻しのとき）

1. 対象：`docs/development-roadmap.md` の `## 開発の節目で確認すること`、`scriptsaber-core` の項目／期待する状態：基点 ed23e23 の文「リポジトリのルートで `cargo test --offline --locked` が通る。」が、「単体でビルド・テストできる。」の直後に、リンク `[コアの Cargo 設定](../Cargo.toml)` の前に戻っている。行頭の `- ` 以外は基点と同じ文面にする（`[x]` は戻さない）／確認方法：`Select-String -Path docs\development-roadmap.md -SimpleMatch -Pattern 'リポジトリのルートで `cargo test --offline --locked` が通る。' -Encoding UTF8` が 1 件。`doc-links`。SPEC の A5。
2. 対象：`docs/studio-architecture.md` の `## 配布とアダプターの構成` の 2 段落目の末尾のリンク／期待する状態：表示名 `[開発の順序]` を、改名後の見出しに合わせて `[公式 Studio の配布と構成]` にする。リンク先 `development-roadmap.md#公式-studio-の配布と構成` は変えない。実装順序の節はこのタスクで削除したため、古い表示名を残さない（AGENTS.md「文書はコードと同じ変更で同期する」、SPEC の設計の「共通」にある最小限の言い換え）／確認方法：`Select-String -Path docs\studio-architecture.md -SimpleMatch -Pattern '[開発の順序]' -Encoding UTF8` が 0 件。`doc-links`。
3. 対象：最終確認／期待する状態：1. と 2. の後で、`full` の全項目が終了コード 0。REPORT.md に第 2 回を追記し、A4 は Git Bash の `git grep`（または同じ条件の `Select-String`）で数えた結果を書く／確認方法：`full`。

## 第 2 回（2026-12-01）

- 判定：合格
- 対象：ed23e23..579dd90（第 2 回の対応は ad2c3f6..579dd90）

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | `doc-links` が `all links resolve`、終了コード 0 |
| A2 | 合格 | OS の一時フォルダーに HEAD の worktree を作り、`docs/studio-cli.md` の `## テスト` を `## テスト手順` に変えて `doc-links` を実行した。`README.md: docs/studio-cli.md#テスト (missing anchor)` を出力し、終了コード 1。`git checkout` で戻して再実行すると `all links resolve`、終了コード 0。worktree は削除し、リポジトリの作業ツリーは変えていない |
| A3 | 合格 | SPEC の A3 の検索（Windows PowerShell の `Select-String`）が 0 件 |
| A4 | 合格 | Git Bash の `git grep -n -E '"(start\|end)":[1-9]\|(start\|end): [1-9]' -- docs README.md` が 0 行・終了コード 1。同じ検索を基点 ed23e23 に対して実行すると 8 行 |
| A5 | 合格 | `git grep -n -E '^- \[[ x]\]' -- docs` が 0 行・終了コード 1 |
| A6 | 合格 | `60 fps` は `docs/studio-architecture.md` の 120 行目の 1 件。`## 共通コアから得る解析・評価結果`（102 行目）の中で、`### 要素と本文の対応`（122 行目）の前 |
| A7 | 合格 | `development-roadmap.md` に残す 6 節と `## 公式 Studio の配布と構成` がある。`git diff ed23e23..HEAD -- docs/development-roadmap.md docs/studio-vision.md` で、`## 未実装の言語設計方針` 以降と、`## Etched Saber で確認する制作の流れ` の 6 項目に差分はない（`studio-vision.md` の差分は、6 項目の後の段落のリンク 1 か所と、削除した節だけ） |
| A8 | 合格 | `git diff --name-only ed23e23..HEAD` は対象 5 文書、`tasks/COMMANDS.md`、`tools/CheckDocLinks.ps1`、T002 のタスクフォルダー、`tasks/HANDOFF.md`。`tasks/HANDOFF.md` は指示書セッション（c04f538）と第 1 回の受け入れ（ad2c3f6）での変更 |
| A9 | 合格 | `doc-links`、`core-test`（全テストバイナリで失敗 0）、`core-lint`（fmt・clippy）、`studio-test`（7・9・41・21・5 passed、失敗 0）、`studio-lint`（fmt・clippy）、`web-test`（WSL で typecheck、`npm test` 49 pass / 0 fail、build）、`cs-build`（0 個の警告・0 エラー）、`interop`（`core-dll` の後に PASS）。すべて終了コード 0 |

### 第 1 回の修正指示の確認

1. `Select-String -Path docs\development-roadmap.md -SimpleMatch -Pattern 'リポジトリのルートで `cargo test --offline --locked` が通る。' -Encoding UTF8` が 1 件。`git diff 4f0dbeb..HEAD -- docs` で、「単体でビルド・テストできる。」の直後、`[コアの Cargo 設定](../Cargo.toml)` の前に戻っており、文面は基点と同じ。`[x]` はない。
2. `Select-String -Path docs\studio-architecture.md -SimpleMatch -Pattern '[開発の順序]' -Encoding UTF8` が 0 件。表示名は `[公式 Studio の配布と構成]`、リンク先は変わっていない。
3. 上の A9 のとおり `full` が合格。REPORT の第 2 回の A4 は Git Bash の `git grep` で数えている。

### 範囲・禁止事項・整理・記録

- 範囲：第 2 回の差分は `docs/development-roadmap.md` と `docs/studio-architecture.md` の各 1 行の置換と、T002 の記録だけ。全体でも SPEC の「変更範囲」と新規作成の `tools/CheckDocLinks.ps1` に収まる。
- 禁止事項：テストの差分はない。`Cargo.toml`・`Cargo.lock`・`package.json`・`package-lock.json`・`*.csproj` の差分もない。公開インターフェースの変更は SPEC の「インターフェース」のアンカーの改名・削除だけ。第 1 回で指摘したデータの削除は解消した。
- 整理：SPEC の削除・一本化の対象はすべて消えている。改名した見出しへのリンクの表示名も直っている。`tools/CheckDocLinks.ps1` は第 1 回から変わっておらず、デッドコード・デバッグ出力・`TODO` はない。余計なファイルの追加もない。
- 記録：PROGRESS と REPORT の第 2 回のコミット（163feb1・39ff4e8・579dd90）は実態と一致する。PLAN の追記 R1-1〜R1-3 は修正指示 1〜3 を写したもの。BLOCKED はなし。DECISIONS に第 2 回の追記はなく、必要な判断もなかった。

### 指摘

- なし。

### 修正指示（差し戻しのとき）

- なし。
