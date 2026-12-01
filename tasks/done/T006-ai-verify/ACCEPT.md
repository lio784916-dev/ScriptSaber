# ACCEPT <ID>

受け入れセッションが回ごとに追記する。

<!-- 書式
## 第 1 回（<日付>）

- 判定：合格 / 条件付き合格 / 差し戻し
- 対象：<基点コミット>..<HEAD のコミット>

### 受け入れ条件
| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | | |

### 範囲・禁止事項・整理・記録
- 範囲：
- 禁止事項：
- 整理：
- 記録：

### 指摘
- <条件付き合格の軽微な指摘。なければ「なし」>

### 修正指示（差し戻しのとき）
1. 対象：／期待する状態：／確認方法：
-->

## 第 1 回（2026-12-01）

- 判定：差し戻し
- 対象：`7ede7e9..f4a906a`（実装は `8afefab..f4a906a`）

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | `ai verify full` の `ai-test`・`ai-lint` が合格（run `1796125589212-90696`） |
| A2 | 合格 | `target/release/ai.exe verify full` が終了コード 0、11/11。`result.json` と `done.json` が設計 5 の形（run `1796125589212-90696`） |
| A3 | 合格 | 基点の `tasks/COMMANDS.md` の 12 ID と `full` の構成が、同じ引数で `tasks/commands.toml` にある。`cs-build` は `{gameDir}` |
| A4 | 合格 | `tests/diff.rs` に 8 規則の検出と除外のテストがあり、`ai-test` で合格 |
| A5 | 合格 | `timeout_stops_the_process_tree`（`ai-test`） |
| A6 | 合格 | `fail_fast_stops_after_the_first_failure`、`unknown_id_exits_two` ほか（`ai-test`） |
| A7 | 合格 | `root_and_game_dir_resolve_in_a_worktree`（`ai-test`） |
| A8 | 不合格 | 死んだ PID のロックを取り直さない。`target/ai/device.lock` に `999999`（存在しない PID）を書いて `ai verify device --param input=examples/blade-and-grip.scriptsaber` を実行すると、終了コード 1、ログは `is held by the live process 999999`（run `1796125626746-83532`）。`process_alive` は `tasklist` の終了コードで判定しているが、`tasklist /FI "PID eq <死んだ PID>"` は一致がなくても終了コード 0 を返す。テスト `lock_is_retaken_when_the_pid_is_dead` が通るのは、PID に `4294967294` を使い、`tasklist` が引数の誤りで終了コード 1 を返すためである |
| A9 | 合格 | `ai verify device --param input=examples/blade-and-grip.scriptsaber --param requirePixels=blade.body,grip.body` が終了コード 0（run `1796125636280-88180`、harness `5bbb47a61636430fa056c6d9626adf63`、`ok: true`、`phase: complete`）。`request.json` の `requirePixels` は 2 要素、`requiredPartPixelsMeasured: true` |
| A10 | 判定保留（SPEC の誤り） | SPEC の基点 `7ede7e9` は、指示書セッションのコミットより前で、範囲外の 2 件を拾う（B1）。意図した対象の `--base 8afefab` で同じ指定を実行すると、終了コード 0（run `1796125615970-91596`）。SPEC の補正は人の判断待ち |
| A11 | 合格 | `full` の `doc-links` が合格 |

### 範囲・禁止事項・整理・記録

- 範囲：実装の変更（`8afefab..f4a906a`）は、すべて SPEC の変更範囲の中。`.inbox/` と `tasks/HANDOFF.md` は指示書セッションのコミットによる。
- 禁止事項：既存のテストの変更なし。依存は `tools/ai` の許可した 4 つと開発用の `tempfile` だけ。ルートの `Cargo.toml`・`Cargo.lock` の変更なし。
- 整理：`tasks/COMMANDS.md` からコマンドの文字列と `full` の構成が消え、`commands.toml` だけにある。コメントアウト・デバッグ出力・`TODO` なし。
- 記録：D1〜D4 は SPEC の範囲内。D4（`device` は `target/release/ai.exe` から起動し、`-Command` で渡す）は理由が妥当。B1 は SPEC の誤りで、実装の責任ではない。

### 指摘

- `requirePixels` の扱い（省略可能であることと ` -RequirePixels` の組み立て）が、`src/main.rs` と `src/run.rs` に名前で埋め込まれている。汎用の実行部が TestHarness の引数を知っている。後のタスクで `commands.toml` の宣言へ移すか検討する。
- ロックで不合格になった ID は、`result.json` からは理由が分からない（ログにだけ `lock:` が出る）。
- `tasks/COMMANDS.md` から、テストを絞るときの例（`cargo test --offline --locked --test trails` など）が消えた。「PowerShell 5.1 の引数の注意」の「`-Command` で包まない」と、`device` の定義が `-Command` を使うことの関係が書かれていない。

### 修正指示（差し戻しのとき）

1. 対象：`tools/ai/src/run.rs` の `process_alive` と `tools/ai/tests/device.rs` の `lock_is_retaken_when_the_pid_is_dead`／期待する状態：存在しない PID（終了済みのプロセスの PID）のロックを取り直す。判定は `tasklist` の終了コードではなく、出力に該当 PID の行があるかで行う。テストは、起動して終了を待ったプロセスの PID をロックに書いて検査する（`4294967294` のような、`tasklist` が拒否する値は使わない）／確認方法：`ai-test`、および `target/ai/device.lock` に `999999` を書いてから `ai verify device --param input=examples/blade-and-grip.scriptsaber` が実機を起動して合格すること。
2. 対象：`tools/ai/src/run.rs` のタイムアウト／期待する状態：`timeout` は `run` の各コマンドごとではなく、ID 全体の期限として数える（2 つ目以降のコマンドは残り時間で実行する）／確認方法：`ai-test` に、2 つのコマンドの合計が期限を超える ID が `timedOut: true` になるテストを足す。
3. 対象：`tools/ai/src/diff.rs` の `parse_patch`（再現：一時フォルダーの Git リポジトリで、`a/日本.txt` に `TODO` の行を足し、`a/tests/t.txt` から `-- old` の行を消して `ai verify --base HEAD` を実行すると、どちらの違反も出ずに終了コード 0）／期待する状態：(a) 日本語などの非 ASCII を含むパスの変更行も検査される（`git` に `-c core.quotepath=false` を渡すなど）。(b) 削除行の中身が `-- ` で始まる場合や、追加行の中身が `++ ` で始まる場合に、ファイルの見出しと取り違えない（hunk の行数で範囲を数えるなど）／確認方法：`ai-test` に、非 ASCII のパスの `marker` 違反と、`-- ` で始まる行を削除したテストファイルの `test-change` 違反を検出するテストを足す。

## 第 2 回（2026-12-01）

- 判定：条件付き合格
- 対象：`7ede7e9..038d108`（差し戻し対応は `52bd3f8..038d108`）

### 受け入れ条件

| # | 結果 | 根拠（コマンド・結果・runId） |
| --- | --- | --- |
| A1 | 合格 | `ai verify full` の `ai-test`・`ai-lint` が合格（run `1796126767613-86300`） |
| A2 | 合格 | `target/release/ai.exe verify full` が終了コード 0、11/11（run `1796126767613-86300`） |
| A3 | 合格 | 第 1 回から変更なし |
| A4 | 合格 | `ai-test`。第 1 回の再現（一時フォルダーの Git リポジトリで、`a/日本.txt` に `TODO` の行を足し、`a/tests/t.txt` から `-- old` の行を消す）で、`marker` と `test-change` の 2 件を検出した |
| A5 | 合格 | `ai-test`（ID 全体の期限のテストを含む） |
| A6 | 合格 | `ai-test` |
| A7 | 合格 | `ai-test` |
| A8 | 合格 | `target/ai/device.lock` に `999999` を書いてから A9 のコマンドを実行し、ロックを取り直して実機が合格。終了後にロックファイルは消えた（run `1796126790634-87268`）。`ai-test` の `lock_is_retaken_when_the_pid_is_dead` は、終了を待ったプロセスの PID を使う |
| A9 | 合格 | 同じ実行で harness `ea5c087500924fbcae16e04c44dddda7`、`ok: true`、`phase: complete`、`exitCode: 0`。`request.json` の `requirePixels` は 2 要素 |
| A10 | 合格 | SPEC 補正後のコマンド（`--base 8afefab`）が終了コード 0（run `1796126817115-22292`） |
| A11 | 合格 | `full` の `doc-links` |

### 範囲・禁止事項・整理・記録

- 範囲：差し戻し対応の変更は `tools/ai/src/`・`tools/ai/tests/` と記録ファイルだけ。
- 禁止事項：既存のテストの削除・skip・期待値の変更なし（`lock_is_retaken_when_the_pid_is_dead` の PID の作り方の変更は修正指示 1 による）。依存の追加なし。
- 整理：`header_path` と `hunk_start` を消して `hunk_range` に置き換えた。旧コードは残っていない。
- 記録：D5（パッチの節を `--name-status` と同じ順で対応させる）は妥当。REPORT に、R1-1 の最初の実機の不合格（`allFramesCustomTrails`・`customTrailMeasurements`）が、ロックとは別の前からある不安定さとして記録されている。

### 指摘

- 第 1 回の指摘 3 件（`requirePixels` の名前の埋め込み、ロックによる不合格の理由が `result.json` にないこと、COMMANDS.md の記述の欠け）は残る。HANDOFF の次のタスク候補へ移す。
- 実機の `allFramesCustomTrails`・`customTrailMeasurements` が、同じ入力でときどき不合格になる（REPORT 第 2 回の harness `b5eb114845f849b6a4186eddae43615b`、`6018f1e588f94374b321a8fa68bd6398`）。HANDOFF の次のタスク候補へ移す。
