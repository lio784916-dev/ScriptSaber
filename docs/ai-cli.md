# `ai run`

作業モデル（opencode）に、読み取り専用の仕事を 1 つ渡す。調査、裏取り、計画の材料集めに使う。`ai verify` の使い方は [検証コマンド](../tasks/COMMANDS.md) を参照する。

## 使い方

```powershell
cargo run --release --locked --manifest-path tools/ai/Cargo.toml -- run "<指示>"
```

- 指示は、引数 1 つか `--file <パス>`（UTF-8 のテキスト）のどちらかで渡す。両方ある場合と、どちらもない場合は、使い方の誤りになる。
- `--model <provider/model>` と `--timeout <秒>` は、[設定](#設定)の値をその 1 回だけ上書きする。
- 作業ディレクトリは、今のチェックアウトのルートとする。
- 指示と `tools/ai/prompts/run.md` を合わせたメッセージが 30,000 文字を超えるときは、起動せずに使い方の誤りにする。

## 設定

`tools/ai/config.toml` に、作業モデルと起動の設定を書く。

```toml
[worker]
model = "openrouter/deepseek/deepseek-v4.1-flash-1017"
opencode = "opencode"   # 実行ファイル。PATH から探す
timeout = 600           # 秒
```

`tools/ai/opencode.jsonc` は、読み取り専用のエージェント `ai-read` を 1 つだけ定義する。権限の規則は、そのエージェントの中に書く。すべての操作を拒否したうえで、`read`・`glob`・`grep` と、`git log`・`git show`・`git diff`・`git status`・`git grep` だけを許可する。`read` で `.env` と `.env.*` を読む操作は、許可のあとに拒否の規則を置いて止める（opencode は最後に一致した規則を使う）。`ask` は使わない。`tools/ai/prompts/run.md` でも、秘密情報はどのツールでも読まないよう作業モデルに指示する。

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
| `done.json` | 成果物の一覧。最後にアトミックに公開する |

標準出力には、`report.md` の本文と、そのあとに検査の要約を出す。

## 検査

返答は、次の 3 つの検査にかける。1 つでも不合格なら、`result.json` の `ok` は `false` になる。

| 検査 | 合格する条件 |
| --- | --- |
| `sections` | `## 結論`、`## 証拠`、`## 確認できなかった点` の 3 つの見出しが、この順にそろう |
| `citations` | `## 証拠` の中の `path:line` がすべて実在するファイルを指し、行がファイルの行数を超えない。引用が 1 つ以上ある |
| `readonly` | 起動の前後で、今のチェックアウトの `HEAD` と `git status --porcelain=v1 --untracked-files=all` の出力が変わらない |

- 引用は、`<パス>:<行>` と `<パス>:<行>-<行>` の形を認識する。先頭のバッククォートは無視し、パスの `\` は `/` に直して照合する。
- 引用ごとの結果は `ok`・`missing-file`・`line-out-of-range` のどれかで、`result.json` の `citations` に入る。
- 要約には、検査ごとの合否、不合格の引用（最大 20 件）、拒否された操作の件数、費用の合計、`result.json` のパスを出す。

## 終了コード

| コード | 意味 |
| --- | --- |
| `0` | opencode が `stop` で終わり、すべての検査に合格した |
| `1` | opencode の失敗、タイムアウト、または検査の不合格 |
| `2` | 使い方や設定の誤り。opencode の実行ファイルが見つからない場合を含む |
