# `ai run`

作業モデル（opencode）に、1 つの仕事を渡す。既定は読み取り専用で、調査・裏取り・計画の材料集めに使う。`--write` を付けると、使い捨ての worktree で小さな変更を行わせ、結果を別のブランチで返す。`ai verify` の使い方は [検証コマンド](../tasks/COMMANDS.md) を参照する。

## 使い方

### 読み取り専用

```powershell
cargo run --release --locked --manifest-path tools/ai/Cargo.toml -- run "<指示>"
```

- 指示は、引数 1 つか `--file <パス>`（UTF-8 のテキスト）のどちらかで渡す。両方ある場合と、どちらもない場合は、使い方の誤りになる。
- `--model <provider/model>` と `--timeout <秒>` は、[設定](#設定)の値をその 1 回だけ上書きする。
- 作業ディレクトリは、今のチェックアウトのルートとする。
- 指示と `tools/ai/prompts/run.md` を合わせたメッセージが 30,000 文字を超えるときは、起動せずに使い方の誤りにする。

### 書き込み

```powershell
cargo run --release --locked --manifest-path tools/ai/Cargo.toml -- run --write `
  [--check <ID|グループ>]... [--param <名前>=<値>]... `
  [--scope <glob>]... [--allow-deps <glob>]... [--allow-test-change <glob>]... `
  [--model <provider/model>] [--timeout <秒>] (<指示> | --file <パス>)
```

- `--write` がないときの `--check`・`--param`・`--scope`・`--allow-deps`・`--allow-test-change` は、使い方の誤りになる。
- `--check` の ID とグループは、起動の前に `tasks/commands.toml` で解決する。解決できない場合と、必須の `params` が欠けている場合も、worktree を作る前に使い方の誤りになる。
- `--check`・`--param`・`--scope`・`--allow-deps`・`--allow-test-change` の意味は、`ai verify` の同じ名前のオプションと同じとする。
- `--model`・`--timeout`・`--file`・メッセージの長さの上限は、読み取り専用と同じである。

## 流れ（書き込み）

1. 今のチェックアウトの `HEAD` を基点として記録し、`HEAD` と `git status --porcelain=v1 --untracked-files=all` のスナップショットを取る。
2. `runId` を決め、`git worktree add -b ai/<runId> <元のチェックアウト>/target/ai/worktrees/<runId> <基点>` で worktree を作る。
3. worktree を作業ディレクトリにして、エージェント `ai-write` で opencode を起動する。メッセージは、`tools/ai/prompts/write.md`、`## 依頼`、指示の本文をこの順につないだものとする。
4. opencode の終了後に、4 つの検査を行う（[検査](#検査)）。
5. worktree に変更があれば、`git add -A`、`git commit -m "ai run <runId>"` の順にコミットする。検査が不合格でもコミットする。フックは飛ばさない。
6. worktree を消す。変更がなかった場合はブランチも消す。worktree を消せなかった場合は、残したまま `result.json` に記録する。
7. opencode を起動できなかった場合（実行ファイルがないなど）は、worktree とブランチを消して、使い方の誤り（終了コード 2）にする。

取り込むかどうかは、メインのチャットと人が決める。CLI は、統合ブランチやタスクブランチへは取り込まない。

## 設定

`tools/ai/config.toml` に、作業モデルと起動の設定を書く。

```toml
[worker]
model = "openrouter/deepseek/deepseek-v4.1-flash-1017"
opencode = "opencode"   # 実行ファイル。PATH から探す
timeout = 600           # 秒
```

`tools/ai/opencode.jsonc` は、エージェントを 2 つ定義する。権限の規則は、それぞれのエージェントの中に書く。どちらもすべての操作を拒否したうえで、許可の規則を置き、最後に `read` で `.env` と `.env.*` を読む操作を拒否する（opencode は最後に一致した規則を使う）。`ask` は使わない。

- `ai-read`：読み取り専用。`read`・`glob`・`grep` と、`git log`・`git show`・`git diff`・`git status`・`git grep` だけを許可する。
- `ai-write`：`read`・`glob`・`grep`・`edit` と、`cargo fmt`・`cargo test`・`cargo clippy`・`cargo build`・`dotnet build`・`git status`・`git diff`・`git log`・`git show` だけを許可する。

`ai-write` は worktree の外を触れない。worktree の外への操作は `external_directory` で止まる。ただし、シェルの絶対パスへのリダイレクトは規則をすり抜けることがあるため、`original` 検査と `diff` 検査で事後に検出する。`tools/ai/prompts/run.md` と `tools/ai/prompts/write.md` でも、秘密情報はどのツールでも読まないよう作業モデルに指示する。

CLI は、子プロセスにだけ環境変数 `OPENCODE_CONFIG` を渡す。リポジトリのルートに opencode の設定は置かないため、人が対話で使う opencode には影響しない。opencode のキーと認証には、CLI は触れない。

## 成果物

成果物は、元のチェックアウトの `target/ai/runs/<runId>/` に置く。

| ファイル | 内容 |
| --- | --- |
| `prompt.md` | 送ったメッセージ |
| `events.jsonl` | opencode の標準出力（そのまま） |
| `stderr.log` | opencode の標準エラー出力 |
| `report.md` | 最終的な返答 |
| `result.json` | 実行の結果と検査の結果 |
| `logs/<ID>.log` | `--check` の ID ごとの出力（書き込みのみ） |
| `done.json` | 成果物の一覧。最後にアトミックに公開する |

`result.json` は、読み取り専用では `mode` が `"read"` になり、書き込みでは `"write"` になる。書き込みの結果には、これに加えて次の項目が入る。

| 項目 | 内容 |
| --- | --- |
| `base` | 基点のコミット |
| `branch` | コミットを載せた `ai/<runId>`。変更がなければ `null` |
| `commit` | コミット。変更がなければ `null` |
| `diffStat` | `git diff --stat <基点> <commit>` の出力。変更がなければ `null` |
| `worktreeRemoved` | worktree を消せたかどうか |
| `diff` | `ai verify` の `diff` と同じ形の差分の検査結果 |
| `commands` | `ai verify` の `commands` と同じ形の `--check` の結果 |

標準出力には、`report.md` の本文と、そのあとに要約を出す。書き込みの要約には、ブランチ、コミット、`diffStat`、検査ごとの合否、差分の違反（最大 20 件）、`--check` の ID ごとの合否、拒否された操作の件数、費用の合計、`result.json` のパスを出す。

## 検査

### 読み取り専用

返答は、次の 3 つの検査にかける。1 つでも不合格なら、`result.json` の `ok` は `false` になる。

| 検査 | 合格する条件 |
| --- | --- |
| `sections` | `## 結論`、`## 証拠`、`## 確認できなかった点` の 3 つの見出しが、この順にそろう |
| `citations` | `## 証拠` の中の `path:line` がすべて実在するファイルを指し、行がファイルの行数を超えない。引用が 1 つ以上ある |
| `readonly` | 起動の前後で、今のチェックアウトの `HEAD` と `git status --porcelain=v1 --untracked-files=all` の出力が変わらない |

- 引用は、`<パス>:<行>` と `<パス>:<行>-<行>` の形を認識する。先頭のバッククォートは無視し、パスの `\` は `/` に直して照合する。
- 引用ごとの結果は `ok`・`missing-file`・`line-out-of-range` のどれかで、`result.json` の `citations` に入る。
- 要約には、検査ごとの合否、不合格の引用（最大 20 件）、拒否された操作の件数、費用の合計、`result.json` のパスを出す。

### 書き込み

| 検査 | 合格する条件 |
| --- | --- |
| `sections` | `## 結論`、`## 変更`、`## 確認できなかった点` の 3 つの見出しが、この順にそろう |
| `diff` | 基点との差分に、`ai verify --base` の規則の違反がない |
| `commands` | `--check` の ID がすべて合格する。`--check` がなければ合格とする |
| `original` | 起動の前後で、今のチェックアウトのスナップショットが変わらない |

- `diff` の規則と `--scope`・`--allow-test-change`・`--allow-deps` の意味は、`ai verify --base` と同じである。
- `commands` は、今のチェックアウトの `tasks/commands.toml` の定義を使い、worktree をルートにして実行する。worktree の中の定義は使わないため、作業モデルが定義を書き換えても判定は変わらない。

## 終了コード

| コード | 意味 |
| --- | --- |
| `0` | opencode が終了コード 0 で、時間切れにならず、`stop` で終わり、すべての検査に合格した |
| `1` | opencode の失敗、タイムアウト、または検査の不合格 |
| `2` | 使い方や設定の誤り。opencode の実行ファイルが見つからない場合を含む |
