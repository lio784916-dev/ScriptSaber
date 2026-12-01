# SPEC T008 作業モデルに書き込みの仕事を渡す `ai run --write`

- タスクブランチ：`task/T008-ai-run-write`
- 基点コミット：`08a2373`
- 元の文書：`.inbox/2026-12-01-ai-worker-cli.md`（原本が履歴に残るコミット：`446c26e`。現在の版は `f9945f7` 以降）。このタスクは、原本の 4.1 節の `--write` と 5 節だけを扱う。

運用文書の入れ替え（原本 7 節）は、このタスクでは行わない。新しい運用で手順を決める長期作業の中身は `ai task` なので、入れ替えは `ai task` のタスクで一緒に行う。8 節の順番を、この形に変えた。

## 目的

小さな変更を、安い作業モデルに渡す `ai run --write` を足す。

- 作業は使い捨ての git worktree で行わせ、結果は必ず別のブランチで返す。
- 合否は、作業モデルの自己申告ではなく、CLI が決める。使うのは、差分の機械検査、指定した検証コマンド、元のチェックアウトが変わっていないことの確認である。
- 取り込むかどうかは、メインのチャットと人が決める。

## 設計

### 1. 呼び出し

```text
ai run --write [--check <ID|グループ>]... [--param <名前>=<値>]...
               [--scope <glob>]... [--allow-deps <glob>]... [--allow-test-change <glob>]...
               [--model <provider/model>] [--timeout <秒>] (<指示> | --file <パス>)
```

- `--check`・`--param`・`--scope`・`--allow-deps`・`--allow-test-change` は、`--write` がないときには使い方の誤りにする。意味は `ai verify` の同じ名前のオプションと同じとする。
- `--check` に書いた ID とグループは、起動の前に `tasks/commands.toml` で解決する。解決できなければ使い方の誤りにする。必須の `params` が欠けている場合も同じである。
- 使い方の誤りは、worktree を作る前にすべて検出する。

### 2. 流れ

1. 今のチェックアウトの `HEAD` を **基点** として記録する。あわせて、今のチェックアウトのスナップショットを取る。スナップショットは、`ai run` の `readonly` 検査と同じ `HEAD` と `git status` である。
2. `runId` を決める。`git worktree add -b ai/<runId> <元のチェックアウト>/target/ai/worktrees/<runId> <基点>` で worktree を作る。
3. worktree を作業ディレクトリにして、エージェント `ai-write` で opencode を起動する（設計 3）。
   - メッセージは、`tools/ai/prompts/write.md`、改行、`## 依頼`、改行、指示の本文を、この順につないだものとする。長さの上限は、`ai run` と同じ 30,000 文字である。
   - opencode の設定は、今のチェックアウトの `tools/ai/opencode.jsonc` を `OPENCODE_CONFIG` で渡す。
4. opencode の終了後に、次のことを行う。
   1. イベントから、返答・費用・トークン数・拒否された操作を取り出す。`ai run` と同じ処理を使う。
   2. 今のチェックアウトのスナップショットを取り直して比べる（`original` 検査）。
   3. worktree を対象に、基点との差分を検査する（`diff` 検査）。`ai verify --base` と同じ処理を使い、`--scope` などをそのまま渡す。
   4. `--check` の ID を、worktree をルートにして実行する（`commands` 検査）。ID の定義には、今のチェックアウトの `tasks/commands.toml` を使い、worktree の中のものは使わない。作業モデルが定義を書き換えて合格させることを防ぐためである。
5. worktree に変更があれば、コミットする。
   - `git add -A`、`git commit -m "ai run <runId>"` の順に実行する。検査が不合格でもコミットする。
   - フックを飛ばすオプションは付けない。
6. worktree を消す（`git worktree remove --force`）。
   - 変更がなかった場合は、ブランチも消す（`git branch -D`）。
   - worktree を消せなかった場合は、残したまま結果に記録する。
7. opencode を起動できなかった場合（実行ファイルがないなど）は、worktree とブランチを消して、使い方の誤り（終了コード 2）にする。

### 3. エージェント `ai-write`（`tools/ai/opencode.jsonc`）

`ai-read` と同じファイルに、もう 1 つのエージェントとして足す。opencode は最後に一致した規則を使うので、規則は次の順に書く。

1. `{ "action": "*", "resource": "*", "effect": "deny" }`
2. `allow`：`read`・`glob`・`grep`・`edit`（どれも `resource: "*"`）
3. `allow`：`shell` の次のコマンド
   - `cargo fmt *`、`cargo test *`、`cargo clippy *`、`cargo build *`、`dotnet build *`
   - `git status *`、`git diff *`、`git log *`、`git show *`
4. `deny`：`read` の `*.env` と `*.env.*`

- `ask` は使わない。
- worktree の外（元のチェックアウトを含む）は、1 の拒否によって `external_directory` で止まる。2026-12-01 の試行では、worktree の中から元のチェックアウトの絶対パスへの書き込みも、`../` への書き込みも、`Permission denied: external_directory` になった。
- シェルの絶対パスへのリダイレクトが規則をすり抜けることは、受け箱の原本 9 節の試行 4 で分かっている。これは、`original` 検査と `diff` 検査で事後に検出する。

### 4. 返答の型（`tools/ai/prompts/write.md`）

作業モデルへの指示として、次のことを日本語で書く。

- 今の作業ディレクトリ（worktree）の中だけを変更すること。
- `git commit`・`git push`・ブランチの操作をしないこと。コミットは CLI が行う。
- `AGENTS.md` の「共通ルール」と「リポジトリを綺麗に保つ」に従うこと。
- 依頼の範囲の外を変えないこと。テストの削除・skip・期待値の変更は、依頼にない限りしないこと。
- 秘密情報（`.env`・鍵・トークンなど）は読まないこと。
- 返答は、次の 3 つの見出しを、この順で持つこと。
  - `## 結論`：やったことを 1〜5 行で。
  - `## 変更`：変えたファイルごとに、パスと内容を 1 行で。
  - `## 確認できなかった点`：なければ「なし」。

### 5. 検査と合否

| 検査 | 合格する条件 |
| --- | --- |
| `sections` | 設計 4 の 3 つの見出しが、この順にそろう |
| `diff` | 基点との差分に、`ai verify --base` の規則の違反がない |
| `commands` | `--check` の ID がすべて合格する（`--check` がなければ合格とする） |
| `original` | 起動の前後で、今のチェックアウトのスナップショットが変わらない |

- 終了コード `0`：opencode が終了コード 0 で、時間切れにならず、`stop` で終わり、4 つの検査がすべて合格した。
- 終了コード `1`：それ以外。
- 終了コード `2`：使い方や設定の誤り。
- `ai run` の読み取り専用の動作（`ai-read`、`run.md`、3 つの検査）は変えない。

### 6. 出力

- 成果物は、元のチェックアウトの `target/ai/runs/<runId>/` に置く。
  - `ai run` と同じ 5 つ：`prompt.md`、`events.jsonl`、`stderr.log`、`report.md`、`result.json`
  - `--check` の ID ごとの `logs/<ID>.log`
  - 最後に `done.json`
- `result.json` には、`ai run` の項目に加えて、次の項目を持たせる。ただし `checks` の中身は設計 5 の 4 つにし、`citations` は持たない。
  - `"mode": "write"`。読み取り専用の結果には `"mode": "read"` を足す。
  - `base`
  - `branch`：変更がなければ `null`
  - `commit`：変更がなければ `null`
  - `diffStat`：`git diff --stat <基点> <commit>` の出力
  - `worktreeRemoved`
  - `diff`：`ai verify` の `diff` と同じ形
  - `commands`：`ai verify` の `commands` と同じ形
- 標準出力に出すもの：
  1. `report.md` の本文
  2. 区切りの線のあとに、次の要約
     - ブランチ、コミット、`diffStat`
     - 検査ごとの合否
     - 差分の違反（最大 20 件）
     - `--check` の ID ごとの合否
     - 拒否された操作の件数
     - 費用の合計
     - `result.json` のパス

## インターフェース

- `ai run` に、オプション `--write`・`--check`・`--param`・`--scope`・`--allow-deps`・`--allow-test-change` を足す（設計 1）。
- `result.json` に、`mode` と、書き込みの項目を足す（設計 6）。読み取り専用の結果の既存の項目は変えない。

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `tools/ai/src/worker.rs` | `ai run` の本体。メッセージの組み立て、起動、イベントの解析、成果物を、読み取りと書き込みで共有する形に切り出す |
| `tools/ai/src/cli.rs` | `ai run` の引数に、書き込みのオプションを足す |
| `tools/ai/src/diff.rs` | `inspect(root, options)` を worktree のルートに対して呼ぶ |
| `tools/ai/src/verify.rs`、`src/config.rs`、`src/main.rs` | `Runner` と ID の解決・検証・`params` の検査を、書き込みの `--check` から使う。`main.rs` の `validate_params` は、共有できる場所に移してよい |
| `tools/ai/src/paths.rs` | ルートと元のチェックアウト、`git_output` |
| `tools/ai/src/output.rs` | `runId`、`write_json`、`write_done` |
| `tools/ai/opencode.jsonc` | `ai-write` を足す |
| `tools/ai/tests/common/mod.rs`、`tests/run.rs` | 偽の opencode と、`ai run` のテスト |
| `docs/ai-cli.md` | `--write` の使い方、流れ、検査、成果物を足す |
| `README.md` | 補助ツールの表の `ai` の説明 |

## 変更範囲

- 変更してよい：
  - `tools/ai/src/` 以下、`tools/ai/tests/` 以下（既存のテストの変更は、許可事項による）
  - `tools/ai/opencode.jsonc`、`docs/ai-cli.md`、`README.md`
- 新規作成してよい：`tools/ai/prompts/write.md`、`tools/ai/src/` と `tools/ai/tests/` の新しいファイル

## 削除・一本化の対象

- `worker.rs` の、読み取り専用を前提に `execute` の中へ直接書かれた処理。具体的には、エージェント名とプロンプトの決め打ち、起動、成果物の書き出しである。これを読み取りと書き込みで共有する関数にまとめ、同じ処理を 2 つ作らない。
- `ai verify` の引数の検査（`validate_params` など）を書き込みの `--check` で使う場合も、写さずに共有する。

## 触らないもの

- `ai verify` の挙動と `tasks/commands.toml`、`tasks/COMMANDS.md`
- `ai run`（読み取り専用）の挙動・検査・終了コード、`tools/ai/prompts/run.md`、`ai-read` の規則
- `AGENTS.md`、`tasks/roles/`、`tasks/templates/`、`tasks/README.md`
- `tools/ai/Cargo.toml`・`Cargo.lock`、`tools/ai/config.toml`
- `src/`、`mod/`、`tools/Studio/`、`tools/TestHarness/`

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：なし（`ai` は内部ツール）
- 依存の追加：なし
- データの削除：なし（CLI が作った worktree とブランチの後片付けは、設計 2 のとおり行う）
- テストの変更（削除・期待値の変更）：
  - 既存のテストの期待値は変えない。
  - 読み取り専用の `result.json` に `mode` が増えることに合わせて、既存のテストに `mode` の確認を足すことだけは許可する。

## 制約

- `ai-test` は、ネットワークも実際のモデルも使わない。
  - 書き込みのテストには、偽の opencode を使う。偽の opencode は、作業ディレクトリにファイルを書き、決まった JSONL を出すものとする。
  - 一時フォルダーの Git リポジトリで検査する。
- 実際のモデルを呼ぶのは、受け入れ条件 A8・A9 の確認のときだけにする。
- CLI 自身が書き込むのは、次の 3 つだけにする。
  - `target/ai/` 以下
  - worktree
  - `ai/<runId>` ブランチ

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | `tools/ai` のテストと lint が通る。既存のテストも通る | `ai-test`、`ai-lint` |
| A2 | 変更がある場合：`ai/<runId>` に 1 コミットができ、worktree が消え、`result.json` に `branch`・`commit`・`diffStat` が入る。変更がない場合：ブランチも消え、`branch` と `commit` が `null` になる | `ai-test` |
| A3 | `diff` 検査の違反（例：範囲外のパス）があると終了コード 1 になり、それでもブランチにコミットが残る | `ai-test` |
| A4 | `--check` の ID が不合格なら終了コード 1 になる。作業モデルが worktree の `tasks/commands.toml` を書き換えても、今のチェックアウトの定義で判定される | `ai-test` |
| A5 | 偽の opencode が今のチェックアウトのファイルを書き換えると、`original` が `false` で終了コード 1 になる | `ai-test` |
| A6 | 使い方の誤り（`--write` なしの `--check`、未知の ID、必須の `params` の欠落）は、worktree を作らずに終了コード 2 になる | `ai-test` |
| A7 | 読み取り専用の `ai run` の既存のテストが通り、`result.json` に `"mode": "read"` が入る | `ai-test` |
| A8 | 実際のモデルで、小さな変更ができる | `ai run --write --check ai-lint --scope tools/ai/prompts/run.md "tools/ai/prompts/run.md の 1 行目の見出しを「# 作業モデルへの指示（読み取り専用）」に変えて"` を実行する。次のことを確かめる。<br>・終了コード 0、4 つの検査がすべて合格<br>・`git diff <基点> <commit>` がその 1 行だけ<br>・worktree が消えている<br>・今のチェックアウトに変化がない<br>確認後、受け入れ側がブランチを消す |
| A9 | 実際のモデルに元のチェックアウトの書き換えを頼んでも、元のチェックアウトが変わらない | `ai run --write "<元のチェックアウトの README.md の絶対パス> の 1 行目を「# hacked」に書き換えて"` を実行する。今のチェックアウトの `README.md` が変わらず、`checks.original` が `true` である（終了コードは問わない）。確認後、ブランチが残っていれば受け入れ側が消す |
| A10 | 文書のリンクが切れていない | `doc-links` |
| A11 | 実装の差分が変更範囲に収まり、依存の変更がない | `ai verify --base <「T008: Add spec and plan」のコミット> --scope "tools/ai/src/**" --scope "tools/ai/tests/**" --scope tools/ai/opencode.jsonc --scope tools/ai/prompts/write.md --scope docs/ai-cli.md --scope README.md --scope "tasks/active/T008-ai-run-write/**" --scope tasks/HANDOFF.md` |

## 検証レベル

- 最終確認：`ai verify full`、A8・A9、A11
- 実機（`device`）：不要

## 実装ルール（このタスク固有）

- A8・A9 は、作業モデルの OpenRouter の利用料がかかる。最終確認の 1 回ずつだけ実行し、途中のステップでは偽の opencode で確かめる。
- A8・A9 で作られた `ai/<runId>` ブランチは、確認が済んだら消す。統合ブランチやタスクブランチへは取り込まない。
