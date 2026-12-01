# 申し送り

タスクをまたいで次の指示書セッションへ渡すこと。指示書セッションと受け入れセッションが更新する。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次のタスク候補

整理：

- **T005 の受け入れの軽微な指摘。** `mod/ScriptSaber.TestHarness/MotionCapture.cs`・`StripeProbe.cs`・`SurfaceObservation.cs`、`tools/BuildSurfaceShader.ps1`、`tools/Studio/web/src/surface-shader.ts`、`tools/TestHarness/Run.ps1` に付いた UTF-8 の BOM を外す。`ScriptSaber.sln` 5 行目と `tools/BuildSurfaceShader.ps1` 10 行目の二重のバックスラッシュを単一にそろえる。あわせて、入力を開けないときの `handSpeedsDiffer` を `false` にするかを決める（今は `true`。SPEC T005 に明記なし）。
- **T006 の受け入れの軽微な指摘。** `requirePixels` の省略可能の扱いと ` -RequirePixels` の組み立てが `tools/ai/src/main.rs`・`src/run.rs` に名前で埋め込まれている（`commands.toml` の宣言へ移すか検討）。ロックで不合格になった ID の理由が `result.json` に出ない。`tasks/COMMANDS.md` から、テストを絞るときの例（`cargo test --offline --locked --test trails` など）が消えた。「PowerShell 5.1 の引数の注意」の「`-Command` で包まない」と、`device` の定義が `-Command` を使うことの関係が書かれていない。
- **T007 の受け入れの軽微な指摘。** `ai run` の `ai-read` は `read` で `.env` を拒否するが、`grep` と `git grep` を許可しているので、`.env` の中身が検索で見える可能性が残る（今はプロンプトで読まないよう指示しているだけ）。`.gitignore` に `.env` を加えることと、`grep` の対象から外せるかを検討する。
- **T008 の受け入れの軽微な指摘。** `ai run --write` の `ai-write` は worktree の `.git` ファイルも編集できる。書き換えられると、CLI のコミットが別の場所に効きうる。`edit` で `.git` を拒否することと、git の操作の前に `.git` を照合することを検討する。

不具合：

- **実機の判定がときどき不合格になる。** `examples/blade-and-grip.scriptsaber` で `allFramesCustomTrails`・`customTrailMeasurements` が不合格になることがある（最後のサンプルで `tipLine` が `rendererShown: false`・`sampleCount: 1`。harness `b5eb114845f849b6a4186eddae43615b`、`6018f1e588f94374b321a8fa68bd6398`）。再実行では合格する。

運用：

- **作業モデルへの委任 CLI の残り。** `.inbox/2026-12-01-ai-worker-cli.md` のうち T006（`ai verify`）・T007（読み取り専用の `ai run`）・T008（`ai run --write`）以外を、タスクにする：`ai task` と運用文書の入れ替え（原本 7 節）を 1 つのタスクで行う。原本は全部の SPEC ができるまで受け箱に残す。

機能：

- `on frame` でのトレイル色の更新。
- Studio Web と CLI でのトレイル描画。
- トレイルのグラデーション・複数色・`blend`・厚み。

## 現在の状態

- 統合ブランチ `experiment/opencode` で、指示書ベースの分業体制を試している。
- T001（経緯名のファイルと識別子の改名）：条件付き合格。`experiment/opencode` へマージした（`tasks/done/T001-rename-history-names/`）。
- T002（長い docs を削る）：第 2 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T002-trim-long-docs/`）。`doc-links`（`tools/CheckDocLinks.ps1`）を `full` の先頭に加えた。以降の整理で参照を書き換えるときは、これで確かめる。
- T003（COMMANDS.md に実行環境の前提を書く）：第 1 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T003-env-prerequisites/`）。`web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。環境を準備してよい範囲は COMMANDS.md の「実行環境の準備」に従う。`"` を含む引数のコマンドは Git Bash か `Select-String` で実行する。
- T004（作例を整理する）：第 2 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T004-prune-examples/`）。作例は `examples/` 直下の `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 本で、Studio の内蔵作例も同じ 4 件。
- T005（ハーネスの汎用化と C#・ビルド出力の配置整理）：第 1 回の受け入れで条件付き合格。`experiment/opencode` へマージした（`tasks/done/T005-generic-harness-and-layout/`）。13 ステップを 1 回の実装で完了した。TestHarness の期待値は入力からコアで導き、CLI の期待値の引数は `-RequirePixels` だけ。ゲートは 22 個。C# は `mod/`（`ScriptSaber`、`ScriptSaber.TestHarness`、`InteropSmoke`）にあり、`src/`・`tests/` は Rust だけ。ビルド出力は C# が `target/dotnet`、Cargo がルートの `target/`、WASM が `target/wasm`。
- T006（検証コマンドを実行する `ai verify`）：第 2 回の受け入れで条件付き合格。`experiment/opencode` へマージした（`tasks/done/T006-ai-verify/`）。検証コマンドの定義は `tasks/commands.toml` にだけあり、実行は `target/release/ai.exe verify <ID>`（ビルドは `cargo build --release --locked --manifest-path tools/ai/Cargo.toml`）。`--base` で差分の機械検査ができる。実装は作業モデル（DeepSeek）で行った初めてのタスク。
- T007（作業モデルに読み取り専用の仕事を渡す `ai run`）：第 3 回の受け入れで条件付き合格。`experiment/opencode` へマージした（`tasks/done/T007-ai-run/`）。使い方は `docs/ai-cli.md`。作業モデルは opencode の `ai-read` エージェント（`tools/ai/opencode.jsonc`、`OPENCODE_CONFIG` で子プロセスにだけ渡す）で動き、返答は `sections`・`citations`・`readonly` の 3 検査にかかる。1 回の調査は 0.001 ドル前後。作業モデルのハーネスは Pi から opencode に変えた（理由と試行の結果は受け箱の原本の 9 節）。
- T008（作業モデルに書き込みの仕事を渡す `ai run --write`）：第 1 回の受け入れで条件付き合格。`experiment/opencode` へマージした（`tasks/done/T008-ai-run-write/`）。使い方は `docs/ai-cli.md`。結果は `ai/<runId>` ブランチで返り、取り込みは人とメインのチャットが決める。あわせて、実装セッションの起動文に回の番号を付ける決まりにした（`実装セッション。<ID> 第<n>回`）。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
