# PLAN T002 長い docs を削る

1 ステップ = 1 コミット。進捗は PROGRESS.md に書き、このファイルには書かない。各ステップの完了条件の `doc-links` は、S1 で加えるコマンドである。

### S1 リンク検査ツールを加える

- 依存：なし
- 作業：
  - 着手前に、対象の 5 文書の行数を基点コミットで数え、PROGRESS.md に記録する（SPEC の実装ルール）。
  - SPEC の設計 1. に従って `tools/CheckDocLinks.ps1` を作る。
  - `tasks/COMMANDS.md` に「文書」の節と `doc-links` を加え、「全体確認」の `full` の先頭に `doc-links` を加える。
- 完了条件：`doc-links` が終了コード 0。SPEC の A2 の手順で、切れたリンクを検出して終了コード 1 になることを確かめる（一時変更は戻し、結果を PROGRESS.md に控える）。

### S2 studio-vision.md と studio-web.md の現状説明を削る

- 依存：S1
- 作業：
  - SPEC の設計 3. に従い、`docs/studio-vision.md` の `## 現在できることと残っていること` を削除する。CLI へのリンクはこのステップでは直さない（S3 で直す）。
  - SPEC の設計 6. に従い、`docs/studio-web.md` の見出しを `## ソース構成` に改名し、最後の段落を削除する。
- 完了条件：`doc-links`。`Select-String -Path docs\studio-vision.md,docs\studio-web.md -Pattern '^#+ (現在できることと残っていること|ソース構成と次の段階)' -Encoding UTF8` が 0 件。

### S3 studio-cli.md の作例専用の手順を削る

- 依存：S1
- 作業：
  - SPEC の設計 2. に従い、4 節を削除し、`paste-commands` の例を `## AI に状態を渡し、回答を貼り付ける` の末尾へ移して `target\studio-session.toml` を使う形に直す。
  - `docs/studio-vision.md` と `docs/studio-architecture.md` から削除した節へのリンクを、設計 2. のとおり直す。
- 完了条件：`doc-links`。`git grep -n -E '"(start|end)":[1-9]' -- docs/studio-cli.md` が 0 行。

### S4 studio-architecture.md の現状説明と作例の確認節を削る

- 依存：S1
- 作業：
  - SPEC の設計 4. に従い、冒頭の現状説明の段落、配布の節の先頭の文、停止 4・7 の文、`## Etched Saber で確認する` を削除する。
  - 性能目標の段落を `## 共通コアから得る解析・評価結果` の末尾へ移し、「Etched Saber の入力」を「公式作例の入力」に直す。
  - `development-roadmap.md` へのリンクは、このステップではまだ直さない（S5 で見出しを改名するときに直す）。
- 完了条件：`doc-links`。SPEC の A6。`git grep -n -E '(start|end): [1-9]' -- docs/studio-architecture.md` が 0 行。

### S5 development-roadmap.md の経緯と現状を削る

- 依存：S1
- 作業：
  - SPEC の設計 5. に従い、優先順位の節の現状の文、配布の節の経緯・現状・AI 連携の段落・マイルストーンを削除し、見出しを `## 公式 Studio の配布と構成` に改名する。
  - `## 現在の実装と残っている整理` を削除する。
  - `## 開発の節目で確認すること` の完了印と過去形の完了記録を外す。
  - `docs/studio-architecture.md` の `development-roadmap.md#公式-studio-の配布と実装順序` へのリンクを、新しいアンカーに直す。ほかにも旧アンカーへのリンクが残っていれば直す。
- 完了条件：`doc-links`。SPEC の A5。

最終確認（`full`。`doc-links` を含む）は、実装ルールの「終わり方」で行う。REPORT.md には、A1〜A9 の結果と、5 文書の行数の前後比較を書く。
