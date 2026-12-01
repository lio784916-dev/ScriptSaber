# PLAN T007 作業モデルに読み取り専用の仕事を渡す `ai run`

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。

### S1 プロセスの実行部の共有

- 依存：なし
- 作業：
  - `ai verify` のプロセスの起動・期限・ツリーの停止を、`ai run` からも使える形に切り出す。
  - `ai verify` の挙動は変えない。
- 完了条件：`ai verify ai-test ai-lint`

### S2 `ai run` の起動と出力

- 依存：S1
- 作業：
  - `config.toml`、`opencode.jsonc`、`prompts/run.md` を作る（設計 2・3・4）。
  - 引数の解釈、メッセージの組み立て、opencode の起動、JSONL の取り出しを実装する（設計 1・3・5）。
  - 成果物、標準出力、終了コードを実装する（設計 6）。
  - A2・A4・A5・A6 のテストを書く。偽の opencode を使う。
  - `docs/ai-cli.md` を書く。`README.md` の補助ツールの表を直す。
- 完了条件：`ai verify ai-test ai-lint doc-links`

### S3 返答の検査

- 依存：S2
- 作業：
  - `sections`・`citations`・`readonly` の検査を実装する（設計 5）。
  - A3 のテストを書く。
  - `docs/ai-cli.md` に、検査の説明を足す。
- 完了条件：`ai verify ai-test ai-lint doc-links`

### S4 最終確認の修正（A7 の引用の認識）

- 依存：S3
- 作業：
  - A7 の実行で、作業モデルが引用をバッククォートで囲み、`citations` が `missing-file` になった。引用の先頭のバッククォートを無視する。
  - `prompts/run.md` で、引用をバッククォートで囲まないよう明示する。
  - バッククォート付きの引用を受け付けるテストを足し、`docs/ai-cli.md` に扱いを書く。
- 完了条件：`ai verify ai-test ai-lint doc-links`
