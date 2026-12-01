# PROGRESS T002

このファイルは上書きで更新する。これだけ読めば、新しいセッションで再開できる状態に保つ。

- 状態：実装中
- 次にやること：S4 で `docs/studio-architecture.md` の現状説明と作例の確認節を削る

| ステップ | 状態 | コミット | メモ |
| --- | --- | --- | --- |
| S1 | 完了 | | `doc-links` 合格。A2 の一時変更で `README.md: docs/studio-cli.md#テスト (missing anchor)` と終了コード 1 を確認し、戻して 0 を再確認 |
| S2 | 完了 | | `doc-links` 合格。`studio-vision.md` の現状節と `studio-web.md` の最後の段落を削除し、見出しを `## ソース構成` に改名 |
| S3 | 完了 | | `doc-links` 合格。4 節を削除し、`paste-commands` の例を AI の節へ移動（`target\studio-session.toml` を使う形に変更）。リンク 2 か所を直した |
| S4 | 未着手 | | |
| S5 | 未着手 | | |

状態は「未着手」「作業中」「完了」「BLOCKED（B 番号）」のいずれか。

## 再開時の注意

基点コミットでの対象 5 文書の行数（`(Get-Content <file> -Encoding UTF8).Count`）：

| 文書 | 行数 |
| --- | --- |
| `docs/studio-cli.md` | 422 |
| `docs/studio-vision.md` | 65 |
| `docs/studio-architecture.md` | 179 |
| `docs/development-roadmap.md` | 136 |
| `docs/studio-web.md` | 159 |
