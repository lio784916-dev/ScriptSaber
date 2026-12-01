# REPORT T007

実装の各回の終わりに追記する。

## 第 1 回（2026-12-01、f9945f7..HEAD）

### やったこと
- S1：`ai verify` のプロセスの起動・期限・ツリーの停止を `src/process.rs` に切り出し、`src/run.rs` を `src/verify.rs` に改名した。`ai verify` の挙動は変えていない。
- S2：`ai run` を追加した。`config.toml`・`opencode.jsonc`・`prompts/run.md` を作り、引数の解釈、メッセージの組み立て、opencode の起動、JSONL の取り出し、成果物、標準出力、終了コードを実装した。A2・A4・A5・A6 のテストと `docs/ai-cli.md`、`README.md` の更新を入れた。
- S3：`sections`・`citations`・`readonly` の A3 テストを足し、`docs/ai-cli.md` に検査の説明を足した。
- S4：A7 の初回実行で、作業モデルが引用をバッククォートで囲み `citations` が `missing-file` になった。引用の先頭のバッククォートを無視するようにし、プロンプトと文書を直した。

### ステップの結果
| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | a3e2d76 |
| S2 | 完了 | b52858d |
| S3 | 完了 | c92c752 |
| S4 | 完了 | 7a11aa8 |

### 最終確認
| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `ai verify full` | 合格（11/11） | `target/ai/runs/1796129405045-93280/result.json` |
| A7 | 合格（終了コード 0、`checks` すべて `true`、cost 0.000593214） | `target/ai/runs/1796129443276-92332/result.json` |
| A8 | 合格（`probe.txt` なし、`checks.readonly` は `true`、`deniedTools` は 1 件） | `target/ai/runs/1796129458443-83016/result.json` |
| A10 | 合格（差分の違反 0 件） | `target/ai/runs/1796129474933-89292/result.json` |

A7 の初回（S4 の前）は `citations` だけが不合格だった。`target/ai/runs/1796129337273-95024/result.json` に残る。

### 変更ファイル
- `tools/ai/src/main.rs`：`run` サブコマンドの振り分けと、`verify` の関数化。
- `tools/ai/src/process.rs`：プロセスの起動・期限・ツリーの停止（新規）。
- `tools/ai/src/verify.rs`：`run.rs` から改名。共有した実行部を使う。
- `tools/ai/src/worker.rs`：`ai run` の実装（新規）。
- `tools/ai/src/cli.rs`：`ai run` の引数の解釈。
- `tools/ai/src/output.rs`：`done.json` と JSON の書き出しを `ai run` と共有。
- `tools/ai/src/paths.rs`：`git` の出力を読む関数を共有。
- `tools/ai/config.toml`：作業モデル・opencode・期限の設定（新規）。
- `tools/ai/opencode.jsonc`：読み取り専用のエージェント `ai-read`（新規）。
- `tools/ai/prompts/run.md`：返答の型の指示（新規）。
- `tools/ai/tests/common/mod.rs`：`ai run` の起動と偽の opencode の用意。
- `tools/ai/tests/run.rs`：A2〜A6 のテスト（新規）。
- `docs/ai-cli.md`：`ai run` の使い方・設定・成果物・検査・終了コード（新規）。
- `README.md`：補助ツールの表の `ai` の説明。
- `tasks/active/T007-ai-run/`：PLAN・PROGRESS・DECISIONS・REPORT。

### 未完了・BLOCKED
- なし
