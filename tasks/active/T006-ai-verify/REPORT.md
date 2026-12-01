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

## 第 2 回（2026-12-01、62b236b..7d6943f）

### やったこと

- R1-1（`62b236b`）：`process_alive` を、`tasklist` の終了コードではなく、出力の行に該当 PID があるかで判定するように直した。`lock_is_retaken_when_the_pid_is_dead` は、起動して終了を待ったプロセスの PID をロックに書く。
- R1-2（`407319d`）：`timeout` を ID 全体の期限として数え、2 つ目以降のコマンドは残り時間で実行するようにした。2 つのコマンドの合計が期限を超えると `timedOut: true` になるテストを足した。
- R1-3（`7d6943f`）：`parse_patch` を、パッチの節を `--name-status` と同じ順で対応させ、hunk の行数で追加行と削除行を数える形に書き換えた。非 ASCII のパスの `marker` 違反、`-- ` で始まる行の `test-change` 違反、`++ ` で始まる行の `test-skip` 違反のテストを足した。3 つとも旧実装では不合格になることを確かめた。

### ステップの結果

| ステップ | 結果 | コミット |
| --- | --- | --- |
| R1-1 | 完了 | `62b236b` |
| R1-2 | 完了 | `407319d` |
| R1-3 | 完了 | `7d6943f` |

### 実行したチェックと結果

| チェック | 結果 | 備考 |
| --- | --- | --- |
| `ai-test`、`ai-lint`、`doc-links` | 合格 | R1-3 の完了条件。run `1796126397602-93152` |
| 死んだ PID（`999999`）のロックからの `device` | 合格 | ai run `1796126196969-84404`、harness `fa794e9b1f6a411bb18171e9532864f1` |
| `ai verify full`（最終確認） | 合格（11/11） | run `1796126423707-93172` |
| `device`（A9、最終確認） | 合格 | ai run `1796126455301-92000`、harness `aba6b240f2d443e1bb19f604e2c40a18` |
| A10 の差分検査 | 合格 | run `1796126489118-92644`（`--base 8afefab`、SPEC 補正後）、記録を書いた後の最終状態で run `1796126519904-93188` |

- R1-1 の最初の `device` は、ゲーム側の判定 `allFramesCustomTrails`・`customTrailMeasurements` で不合格になった（ai run `1796126128482-74080`、harness `b5eb114845f849b6a4186eddae43615b`、最後のサンプルで `tipLine` が `rendererShown: false`・`sampleCount: 1`）。同じ入力の過去の実行にも同じ不合格があり（harness `6018f1e588f94374b321a8fa68bd6398`）、ロックの判定とは別の、前からある不安定さである。2 回目は同じ引数で合格した。

### 実機の `runId`

- ai：`1796126196969-84404`（死んだ PID のロック）、`1796126455301-92000`（A9）
- TestHarness：`fa794e9b1f6a411bb18171e9532864f1`、`aba6b240f2d443e1bb19f604e2c40a18`（どちらも `ok: true`）

### 変更ファイル

- `tools/ai/src/run.rs`：ロックの生存判定、ID 全体の期限。
- `tools/ai/src/diff.rs`：`parse_patch` と `hunk_range`。
- `tools/ai/tests/device.rs`：死んだ PID を、終了を待ったプロセスから取る。
- `tools/ai/tests/verify.rs`：ID 全体の期限のテスト。
- `tools/ai/tests/diff.rs`：非 ASCII のパス、`-- ` と `++ ` で始まる行のテスト。
- `tasks/active/T006-ai-verify/PLAN.md`、`PROGRESS.md`、`DECISIONS.md`、`REPORT.md`：記録。

### 未完了・BLOCKED

- なし。B1 は SPEC の補正（`52bd3f8`）で解決した。差し戻しの 3 件はすべて直した。

