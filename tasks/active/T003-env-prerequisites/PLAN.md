# PLAN T003 COMMANDS.md に実行環境の前提を書く

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。

### S1 PowerShell 5.1 の引数の注意を書く

- 依存：なし
- 作業：
  - `tasks/COMMANDS.md` の冒頭に、SPEC の設計 1 の注意を加える。
  - `tasks/roles/spec.md` の「SPEC の書き方」に、`"` を含むコマンドの実行シェルを明記する項目を加える。COMMANDS.md の該当箇所へリンクする。
- 完了条件：`doc-links`。SPEC の A1・A2 を満たす。

### S2 Studio Web の検証を WSL での実行に書き換える

- 依存：なし
- 作業：
  - `tasks/COMMANDS.md` の「Studio Web」の節を、SPEC の設計 2 のとおりに書き換える。
  - 旧注記（「Windows に入っていなければ WSL で実行する」）を消す。
  - 書いた `web-test` の欄のコマンドを、リポジトリのルートの PowerShell でそのまま実行する。続けて `web-harness` の欄のコマンドも実行する。
- 完了条件：
  - `doc-links`
  - Git Bash で `git grep -n "入っていなければ WSL" -- tasks/COMMANDS.md` が 0 行
  - COMMANDS.md の新しい欄のとおりに実行した `web-test` と `web-harness` が、どちらも終了コード 0 になる
  - `web-harness` の `runId` を PROGRESS に記録する
  - SPEC の A3・A4・A5 と、A7 のうち旧注記の項目を満たす

### S3 実行環境の準備の規則を書く

- 依存：なし
- 作業：
  - `tasks/COMMANDS.md` に「実行環境の準備」の節を設け、SPEC の設計 3 の 4 項目を書く。`docs/studio-web.md` の導入手順へリンクする。
  - `tasks/roles/implement.md` の「禁止事項」の依存の追加の行を、SPEC の設計 4 のとおりに直す。
- 完了条件：
  - `doc-links`
  - SPEC の A6 と、A7 のうち implement.md の項目を満たす
