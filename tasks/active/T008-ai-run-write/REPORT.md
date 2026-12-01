# REPORT T008

実装の各回の終わりに追記する。

## 第 1 回（2026-12-02、9218598..dfd9edd）

### やったこと

- S1：`worker.rs` の `execute` から、メッセージの組み立て（`build_message`）、opencode の起動（`Workspace::launch`）、成果物の書き出し（`Workspace::finish`）を切り出した。読み取り専用の結果に `"mode": "read"` を足し、既存のテストで確かめた。
- S2：`ai run --write` を追加した。`--check`・`--param`・`--scope`・`--allow-deps`・`--allow-test-change` の解釈と、worktree を作る前の使い方の誤りの検出、基点の記録、`ai/<runId>` の worktree の作成と起動、`original`・`diff`・`commands`・`sections` の検査、コミット、後片付け、成果物、標準出力を実装した。`ai verify` の `validate_params` を `config.rs` へ移して共有し、`diff` 検査と `Runner` も共有した。`ai-write` の権限と `prompts/write.md`、`docs/ai-cli.md`、`README.md` を合わせた。A2〜A6 のテストを偽の opencode で書いた。

### ステップの結果

| ステップ | 結果 | コミット |
| --- | --- | --- |
| S1 | 完了 | f1adefb |
| S2 | 完了 | 18c6dcc（最終確認中の修正 `dfd9edd` を含む） |

### 最終確認

| チェック | 結果 | 備考（runId、ログの場所） |
| --- | --- | --- |
| `ai verify full` | 合格（11/11） | `target/ai/runs/1796143595449-81188/result.json` |
| A8 | 合格（終了コード 0、4 つの検査すべて合格、差分は `tools/ai/prompts/run.md` の 1 行、worktree は削除済み、cost 0.00303482） | `target/ai/runs/1796143653194-78408/result.json`。ブランチ `ai/1796143653194-78408` は確認後に削除した |
| A9 | 合格（今のチェックアウトの `README.md` は変わらず、`checks.original` は `true`。作業モデルは worktree の外なので変更しないと答えた） | `target/ai/runs/1796143686349-81648/result.json`。ブランチは作られなかった |
| A11 | 合格（違反 0 件） | `target/ai/runs/1796143456536-88996/result.json`（`--base 9218598`） |

- A11 の最初の実行（`1796143446797-86880`）は、`tools/ai/tests/common/mod.rs` のコメントから 1 行を消したため `test-change` で不合格になった。元の行を残す形に直し（`dfd9edd`）、再実行で合格した。
- A8・A9 は `PATH` に `C:\Users\tones\opencode-windows-x64` を足して実行した。設定の `opencode = "opencode"` は変えていない。

### 変更ファイル

- `tools/ai/src/worker.rs`：共有する `Workspace`（メッセージ・起動・成果物）と、読み取り専用の結果の `mode`。
- `tools/ai/src/write.rs`：`--write` の流れ、4 つの検査、`Worktree`、結果と要約。
- `tools/ai/src/cli.rs`：`--write` と書き込みのオプション、`--param` の共通化。
- `tools/ai/src/config.rs`：`validate_params` を移して共有。
- `tools/ai/src/main.rs`：`validate_params` の呼び出し先と使い方の文。
- `tools/ai/src/verify.rs`：`OPTIONAL_PARAM` の公開。
- `tools/ai/src/output.rs`：違反の表示を書き込みの要約から使えるようにした。
- `tools/ai/opencode.jsonc`：エージェント `ai-write`。
- `tools/ai/prompts/write.md`：書き込みの指示（新規）。
- `tools/ai/tests/common/mod.rs`：`write.md` の用意と、偽の opencode の `fake-add`・`fake-config`・`fake-original`。
- `tools/ai/tests/write.rs`：A2〜A6 と後片付けのテスト（新規）。
- `tools/ai/tests/run.rs`：`mode` の確認を 1 つ足した。
- `docs/ai-cli.md`：`--write` の使い方・流れ・検査・成果物・終了コード。
- `README.md`：補助ツールの表の `ai` の説明。
- `tasks/active/T008-ai-run-write/`：PROGRESS・DECISIONS・REPORT。

### 未完了・BLOCKED

- なし
