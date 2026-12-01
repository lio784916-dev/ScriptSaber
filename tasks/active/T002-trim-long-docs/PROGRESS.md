# PROGRESS T002

このファイルは上書きで更新する。これだけ読めば、新しいセッションで再開できる状態に保つ。

- 状態：作業中
- 次にやること：R1-3（`full` を実行し、REPORT.md に第 2 回を追記する）

| ステップ | 状態 | コミット | メモ |
| --- | --- | --- | --- |
| S1 | 完了 | 014afbb | `doc-links` 合格。A2 の一時変更で `README.md: docs/studio-cli.md#テスト (missing anchor)` と終了コード 1 を確認し、戻して 0 を再確認 |
| S2 | 完了 | 53d24fd | `doc-links` 合格。`studio-vision.md` の現状節と `studio-web.md` の最後の段落を削除し、見出しを `## ソース構成` に改名 |
| S3 | 完了 | a839657 | `doc-links` 合格。4 節を削除し、`paste-commands` の例を AI の節へ移動（`target\studio-session.toml` を使う形に変更）。リンク 2 か所を直した |
| S4 | 完了 | b7dec1c | `doc-links` 合格。A6 は 1 件。性能目標の段落を `## 共通コアから得る解析・評価結果` の末尾へ移した |
| S5 | 完了 | 8ca53fc | `doc-links` 合格。A3 は 0 行、A5 は 0 行。見出しを `## 公式 Studio の配布と構成` に改名し、`studio-architecture.md` のアンカーを直した |
| R1-1 | 完了 | 163feb1 | `Select-String` が 1 件（54 行目）。`doc-links` 合格。基点の文「リポジトリのルートで `cargo test --offline --locked` が通る。」を戻した |
| R1-2 | 完了 | — | `Select-String` の `[開発の順序]` の検索が 0 件。`doc-links` 合格。リンクの表示名を `[公式 Studio の配布と構成]` にした（リンク先は不変） |

状態は「未着手」「作業中」「完了」「BLOCKED（B 番号）」のいずれか。

## 再開時の注意

ACCEPT 第 1 回が差し戻しのため、PLAN の「差し戻し対応 第 1 回」の R1-1〜R1-3 を先に行う。基点コミット `ed23e23` での対象 5 文書の行数と、第 1 回実装後の行数は REPORT.md の第 1 回にある。
