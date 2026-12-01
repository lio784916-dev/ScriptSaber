# PLAN T006 検証コマンドを実行する `ai verify`

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。

### S1 コマンドの定義と実行

- 依存：なし
- 作業：
  - `tools/ai/` のクレートを作る。
  - `tasks/commands.toml` に、全 ID と `full` を移す（設計 2）。
  - 次のものを実装する（設計 2・5）：
    - ID とグループの実行、`needs`、`host = "wsl"`、`{root}`・`{gameDir}`
    - タイムアウトによるプロセスツリーの停止、`--fail-fast`
    - `target/ai/runs/<runId>/` への成果物と `done.json`、終了コード
  - A5・A6・A7 のテストを書く。
  - `tasks/COMMANDS.md` の表を、ID ごとの説明と `ai verify` の使い方に書き換える。`README.md` のツールの表に `ai` を加える。
- 完了条件：
  - `cargo test --locked --manifest-path tools/ai/Cargo.toml`
  - fmt と clippy（`-D warnings`）
  - `ai verify doc-links core-test` が終了コード 0

### S2 差分の検査

- 依存：S1
- 作業：
  - `--base`・`--scope`・`--allow-test-change`・`--allow-deps` と、8 つの規則を実装する（設計 3）。
  - A4 のテストを書く。
  - `tasks/COMMANDS.md` に、差分の検査の使い方を書く。
- 完了条件：`ai verify ai-test ai-lint doc-links`

### S3 実機とロック

- 依存：S1
- 作業：
  - `params`・`--param`・`lock = "device"`・`requirePixels` の検査と受け渡しを実装する（設計 4）。
  - A8 のテストを書く。
  - `tasks/COMMANDS.md` の実機の節の単発の手順を、`ai verify device` に書き換える。常駐セッションの手順は残す。
- 完了条件：`ai verify ai-test ai-lint doc-links`、A9 のコマンド
