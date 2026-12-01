# REPORT T002

実装の各回の終わりに追記する。

## 第 1 回（2026-12-01、c04f538..8ca53fc）

### やったこと

- S1：`tools/CheckDocLinks.ps1` を加え、`tasks/COMMANDS.md` に「文書」の節と `doc-links` を登録し、`full` の先頭に加えた。SPEC の A2 の手順で切れたアンカーを検出することを確かめた。
- S2：`docs/studio-vision.md` の `## 現在できることと残っていること` を削除した。`docs/studio-web.md` の `## ソース構成と次の段階` を `## ソース構成` に改名し、最後の段落を削除した。
- S3：`docs/studio-cli.md` から 4 節（左右色と TOML 復元、PowerShell の AI 出力と Undo、書きかけの式、旧版の表示の共有）を削除した。`paste-commands` の短い例は `## AI に状態を渡し、回答を貼り付ける` の末尾へ移し、`target\studio-session.toml` を `restore` する形に直した。`studio-vision.md` と `studio-architecture.md` のリンクを 1 か所ずつ直した。
- S4：`docs/studio-architecture.md` の冒頭の現状説明、配布の節の経緯の文、停止 4・7 の文、`## Etched Saber で確認する` を削除した。性能目標の段落は `## 共通コアから得る解析・評価結果` の `### 要素と本文の対応` の前へ移し、「Etched Saber の入力」を「公式作例の入力」に直した。
- S5：`docs/development-roadmap.md` の優先順位と配布の節の現状・経緯・AI 連携・マイルストーンを削り、見出しを `## 公式 Studio の配布と構成` に改名した。`## 現在の実装と残っている整理` を削除し、確認項目の完了印と過去形の完了記録を外した。`studio-architecture.md` のアンカーを新しい見出しに直した。

### ステップの結果

| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | 014afbb |
| S2 | 完了 | 53d24fd |
| S3 | 完了 | a839657 |
| S4 | 完了 | b7dec1c |
| S5 | 完了 | 8ca53fc |

### 受け入れ条件の確認

| # | 結果 | 根拠 |
| --- | --- | --- |
| A1 | 合格 | `doc-links` が `all links resolve` を出力し、終了コード 0 |
| A2 | 合格 | `docs/studio-cli.md` の `## テスト` を一時的に `## テスト手順` に変えると、`README.md: docs/studio-cli.md#テスト (missing anchor)` を出力して終了コード 1。元に戻して `all links resolve` と終了コード 0 を再確認（変更はコミットしていない） |
| A3 | 合格 | SPEC の A3 の検索が 0 行（終了コード 1） |
| A4 | 合格 | `git grep -n -E '"(start|end)":[1-9]\|(start\|end): [1-9]' -- docs README.md` が 0 行（終了コード 1） |
| A5 | 合格 | `git grep -n -E '^- \[[ x]\]' -- docs` が 0 行（終了コード 1） |
| A6 | 合格 | `docs/studio-architecture.md` の 120 行目に `60 fps` が 1 件。`## 共通コアから得る解析・評価結果`（102 行目）の中、`### 要素と本文の対応`（122 行目）の前 |
| A7 | 合格 | `development-roadmap.md` の残す 6 節（開発の優先順位、開発中に守る設計方針、公開製品と開発・検証用コードの境界、開発の節目で確認すること、未実装の言語設計方針、初回リリース後の将来構想）と `公式 Studio の配布と構成` がある。`git diff -U0 ed23e23..HEAD -- docs` の変更は `development-roadmap.md` の 9・17・19・28〜38・42〜49・75 行目付近と、`studio-vision.md` の 49 行目以降だけで、未実装の言語設計方針・初回リリース後の将来構想と、`## Etched Saber で確認する制作の流れ` の 6 項目に差分はない |
| A8 | 合格 | `git diff --name-only ed23e23..HEAD` は対象 5 文書、`tasks/COMMANDS.md`、`tools/CheckDocLinks.ps1`、T002 のタスクフォルダー、指示書セッションが更新した `tasks/HANDOFF.md` |
| A9 | 合格 | 下の「最終確認」がすべて終了コード 0 |

対象 5 文書の行数（`(Get-Content <file> -Encoding UTF8).Count`）：

| 文書 | 基点コミット | 実装後 |
| --- | --- | --- |
| `docs/studio-cli.md` | 422 | 261 |
| `docs/studio-vision.md` | 65 | 49 |
| `docs/studio-architecture.md` | 179 | 157 |
| `docs/development-roadmap.md` | 136 | 114 |
| `docs/studio-web.md` | 159 | 157 |

### 最終確認

| チェック | 結果 | 備考 |
| --- | --- | --- |
| `doc-links` | 合格（終了コード 0） | `all links resolve` |
| `core-test` | 合格（終了コード 0） | `trails` 12 passed を含む |
| `core-lint` | 合格（終了コード 0） | `cargo fmt --check` と `cargo clippy -D warnings` |
| `studio-test` | 合格（終了コード 0） | 各テストバイナリの失敗 0 |
| `studio-lint` | 合格（終了コード 0） | `cargo fmt --check` と `cargo clippy -D warnings` |
| `web-test` | 合格（終了コード 0） | WSL の `tools/Studio/web` で `npm run typecheck`・`npm test`・`npm run build` |
| `cs-build` | 合格（終了コード 0） | 警告 0、エラー 0 |
| `interop` | 合格（終了コード 0） | `core-dll` の後に `InteropSmoke` が PASS |

実機（`device`）は不要のため実行していない。`runId` なし。

### 変更ファイル

- `tools/CheckDocLinks.ps1`：新規。Markdown のリンク先とアンカーを検査する。
- `tasks/COMMANDS.md`：「文書」の節と `doc-links` を追加し、`full` の先頭に加えた。
- `docs/studio-cli.md`：作例専用の 4 節を削除し、`paste-commands` の例を移動した。
- `docs/studio-vision.md`：現状の節を削除し、CLI へのリンクを直した。
- `docs/studio-architecture.md`：現状説明・停止番号の文・確認節を削除し、性能目標を移した。リンクを 2 か所直した。
- `docs/development-roadmap.md`：経緯・現状・重複を削除し、見出しを改名し、確認項目の完了印を外した。
- `docs/studio-web.md`：見出しを改名し、最後の段落を削除した。
- `tasks/active/T002-trim-long-docs/PROGRESS.md`、`DECISIONS.md`、`REPORT.md`：記録。

### 未完了・BLOCKED

- なし。
