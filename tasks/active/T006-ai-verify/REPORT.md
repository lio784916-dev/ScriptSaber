# REPORT <ID>

実装の各回の終わりに追記する。

<!-- 書式
## 第 1 回（<日付>、<最初のコミット>..<最後のコミット>）

### やったこと
- S1：
### ステップの結果
| ステップ | 結果 | コミット |
| --- | --- | --- |
### 最終確認
| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
### 変更ファイル
- `<path>`：<要約>
### 未完了・BLOCKED
- <B 番号と影響。なければ「なし」>
-->

## 第 1 回（2026-12-01、1101233..752d2c4）

### やったこと

- S1（`1101233`）：`tools/ai` に独立したクレート `scriptsaber-ai`（バイナリ名 `ai`）を作り、`tasks/commands.toml` に全 ID と `full` を移した。ID・グループ・`needs`・`host = "wsl"`・`{root}`・`{gameDir}`・タイムアウトでのプロセスツリーの停止・`--fail-fast`・成果物と `done.json`・終了コードを実装した。`tasks/COMMANDS.md` を ID の説明と `ai verify` の使い方に書き換え、`README.md` の補助ツールの表に `ai` を足した。
- S2（`9a5d4ca`）：`--base` の差分検査（8 規則と除外オプション）を実装し、A4 のテストを書いた。`tasks/COMMANDS.md` に差分の検査の使い方を書いた。
- S3（`752d2c4`）：`params`・`--param`・`lock`・`requirePixels` の検査と受け渡しを実装し、`device` を `ai verify device` に変えた。A8 のテストを書いた。

### ステップの結果

| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | `1101233` |
| S2 | 完了 | `9a5d4ca` |
| S3 | 完了 | `752d2c4` |

### 実行したチェックと結果

| チェック | 結果 | 備考 |
| --- | --- | --- |
| `ai-test`、`ai-lint`、`doc-links` | 合格 | 各ステップの完了条件として実行 |
| `ai verify full` | 合格（11/11） | run `1796123968638-93080` |
| `device`（A9） | 合格 | ai run `1796124001430-80012`、harness run `19aefea06ce84e7f917badb0ee400313` |
| A10 のコマンド | 不合格（B1） | run `1796124032231-34480`。`.inbox` と `tasks/HANDOFF.md` の 2 件だけ |
| A10 に `.inbox/**` と `tasks/HANDOFF.md` を足したもの | 合格 | run `1796124032219-93888` |

### 実機の `runId`

- ai：`1796124001430-80012`
- TestHarness：`19aefea06ce84e7f917badb0ee400313`（`ok: true`、`exitCode: 0`、`phase: complete`）

### 変更ファイル

- `tools/ai/Cargo.toml`、`tools/ai/Cargo.lock`：独立したクレートと依存（`serde`、`serde_json`、`toml`、`globset`、開発用 `tempfile`）。
- `tools/ai/src/main.rs`、`src/cli.rs`、`src/config.rs`、`src/diff.rs`、`src/output.rs`、`src/paths.rs`、`src/run.rs`：CLI、定義の読み込み、差分検査、成果物、実行。
- `tools/ai/tests/common/mod.rs`、`tests/verify.rs`、`tests/diff.rs`、`tests/device.rs`：A4〜A8 のテスト。
- `tasks/commands.toml`：全 ID・グループ・`params`・`lock`。
- `tasks/COMMANDS.md`：ID の説明と `ai verify` の使い方。
- `README.md`：補助ツールの表に `ai`。
- `tasks/active/T006-ai-verify/PROGRESS.md`、`DECISIONS.md`、`BLOCKED.md`、`REPORT.md`：記録。

### 未完了・BLOCKED

- B1：A10 の `--base 7ede7e9` は指示書セッションのコミット `446c26e`・`8afefab` より前のため、受け箱の原本と `tasks/HANDOFF.md` を `scope` 違反として拾う。A10 以外はすべて合格している（run `1796124032219-93888`）。A10 の基点か `--scope` の修正が必要。

