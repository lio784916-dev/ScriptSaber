# REPORT T003

実装の各回の終わりに追記する。

## 第 1 回（2026-12-01、42b1b1e..5ed848f）

### やったこと
- S1：`tasks/COMMANDS.md` の冒頭に「PowerShell 5.1 の引数の注意」を加えた。`"` が落ちること、Git Bash か `Select-String` で回避すること、`powershell -NoProfile -Command` で包まないことの 3 点。`tasks/roles/spec.md` の「SPEC の書き方」に、`"` を含むコマンドは実行するシェルを明記する項目を加え、COMMANDS.md の該当節へリンクした。
- S2：`tasks/COMMANDS.md` の「Studio Web」を、リポジトリのルートから `wsl.exe --cd "$PWD\tools\Studio\web" bash -lc '...'` で実行する形に書き換えた。`bash -lc` と `--cd` を使う理由、Windows 側で npm を実行しないことを書いた。旧注記（「Windows に入っていなければ WSL で実行する」）を消した。
- S3：`tasks/COMMANDS.md` に「実行環境の準備」の節を設けた（人が用意するもの、セッションが実行してよいものと記録先、禁止するもの、前提が欠けたときの扱い）。`docs/studio-web.md` の「準備とビルド」へリンクした。`tasks/roles/implement.md` の禁止事項の依存の追加の行を、この節を参照する形に直した。

### ステップの結果
| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | 42b1b1e |
| S2 | 完了 | 0c9625b |
| S3 | 完了 | 5ed848f |

### 最終確認
`full`（`doc-links`、`core-test`、`core-lint`、`studio-test`、`studio-lint`、`web-test`、`cs-build`、`interop`）と `web-harness`。

| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `doc-links` | 合格 | `all links resolve` |
| `core-test` | 合格 | 全テスト成功 |
| `core-lint` | 合格 | `cargo fmt --check` と `clippy -D warnings` とも終了コード 0 |
| `studio-test` | 合格 | 全テスト成功 |
| `studio-lint` | 合格 | `cargo fmt --check` と `clippy -D warnings` とも終了コード 0 |
| `web-test` | 合格 | COMMANDS.md の新しい欄のとおりに実行し、終了コード 0 |
| `cs-build` | 合格 | ビルド成功、0 エラー |
| `interop` | 合格 | `core-dll` の後に実行し、`PASS` |
| `web-harness` | 合格 | runId `b4d4851a-3562-49be-9cda-b759ce92bbf1`、75 ゲート合格、失敗なし。成果物は `target/web-harness/runs/b4d4851a-3562-49be-9cda-b759ce92bbf1/` |

S2 のステップ内でも、同じコマンドを実行して `web-test` と `web-harness` の終了コード 0 を確かめた（`web-harness` の runId は `1e8fcd0c-c096-4cfd-ba3e-814f7257a2e2`）。

### 変更ファイル
- `tasks/COMMANDS.md`：PowerShell 5.1 の注意、「実行環境の準備」の節、Studio Web の WSL 実行への書き換え。
- `tasks/roles/spec.md`：`"` を含むコマンドの実行シェルを明記する項目。
- `tasks/roles/implement.md`：依存の追加の禁止事項を、COMMANDS.md の「実行環境の準備」へのリンクに置き換え。
- `tasks/active/T003-env-prerequisites/PROGRESS.md`、`DECISIONS.md`、`REPORT.md`：記録。

### 未完了・BLOCKED
- なし。
