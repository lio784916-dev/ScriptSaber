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

## 差し戻し対応 第 1 回

### R1-1（A8）ロックの生存判定を `tasklist` の出力で行う

- 依存：なし
- 作業：
  - `src/run.rs` の `process_alive` は、`tasklist` の終了コードではなく、出力に該当 PID の行があるかで判定する。
  - `tests/device.rs` の `lock_is_retaken_when_the_pid_is_dead` は、起動して終了を待ったプロセスの PID をロックに書いて検査する（`4294967294` のような、`tasklist` が拒否する値は使わない）。
- 完了条件：`ai-test`、`target/ai/device.lock` に `999999` を書いてから `ai verify device --param input=examples/blade-and-grip.scriptsaber` が実機を起動して合格する。

### R1-2（タイムアウト）期限を ID 全体で数える

- 依存：なし
- 作業：
  - `src/run.rs` の `timeout` を、`run` の各コマンドごとではなく ID 全体の期限として数える。2 つ目以降のコマンドは残り時間で実行する。
  - `ai-test` に、2 つのコマンドの合計が期限を超える ID が `timedOut: true` になるテストを足す。
- 完了条件：`ai-test`

### R1-3（差分の検査）`parse_patch` が非 ASCII のパスと `-- `・`++ ` で始まる行を取り違えない

- 依存：なし
- 作業：
  - `src/diff.rs` の `parse_patch` を直す。
    - `git` が引用符で囲む非 ASCII のパスでも、変更行を検査する。パッチの節を `--name-status` と同じ順で対応させる。
    - 削除行の中身が `-- ` で始まる場合や、追加行の中身が `++ ` で始まる場合に、ファイルの見出しと取り違えない。hunk の行数で範囲を数える。
  - `ai-test` に、非 ASCII のパスの `marker` 違反と、`-- ` で始まる行を削除したテストファイルの `test-change` 違反を検出するテストを足す。
- 完了条件：`ai verify ai-test ai-lint doc-links`
