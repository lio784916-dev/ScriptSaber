# 申し送り

タスクをまたいで次の指示書セッションへ渡すこと。指示書セッションと受け入れセッションが更新する。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次のタスク候補

整理（推奨の順序：WSL の前提 → 作例 → ハーネス → C# → ビルド出力。作例はハーネスの期待値を決め、Web の検証を使う）：

- **作例を整理する。** `examples/design/` をなくして `examples/` に平置きする。Etched 系の段階作例（`etched-blade`、`-static`、`-motion`、`design/etched-saber`）を見直す。参照は約 48 ファイル（T002 調査時点。T002 で docs の分が減る）。
- **ハーネスの作例専用部分を汎用化する。** 対象は `-ExpectEtchedSaberStatic`、`Motion`、`Full` のスイッチと `EtchedSaberExpectation.cs`、`GripStripeProbe.cs`。汎用の期待値指定に寄せる。
- **C# を 1 か所にまとめる。** `src/` で Rust と混在している `src/BeatSaberMod`、`src/Interop`、`src/Unity`、`src/Shaders` をまとめる。`src/BeatSaberMod/.gitignore` はルートの `.gitignore` に一本化する。
- **ビルド出力を一本化する。** `target/`、`tools/Studio/target`、`tools/Studio/desktop/target` を `target/` にそろえる。`npm run build:wasm` と desktop の既定の出力先も対象。
- **WSL で Web を検証する前提を COMMANDS.md に書く。** T001 の受け入れで指摘した。`web-test`・`web-harness` を WSL で動かすには、`wasm32-unknown-unknown` ターゲットと、Playwright の Chromium が使う OS ライブラリー（`playwright install-deps chromium`）が要る。T001 では実装セッションが OS ライブラリーを `apt-get` で入れた（DECISIONS の D1）。COMMANDS.md は `rustup target add` を実装セッションで禁じているが、OS パッケージの扱いは書いていない。実装セッションが環境を準備してよい範囲を、あわせて決める。T002 の受け入れでは、`wsl.exe bash -c` の非ログインシェルで `cargo` が PATH になく、`build:wasm` が失敗した（`bash -lc` で `~/.cargo/env` を読み込むと通る）。シェルの起動方法も書く。
- **PowerShell 5.1 の引数の注意を COMMANDS.md に書く。** T002 の受け入れで指摘した。Windows PowerShell 5.1 からネイティブコマンドへ `"` を含む引数を渡すと、`"` が落ちる。T002 の SPEC の A4（`git grep -E '"(start|end)":[1-9]|...'`）は、基点で 8 行ではなく 2 行しか数えなかった。SPEC で `"` を含む `git grep` を書くときは、Git Bash での実行を指定するか、`Select-String` を使う。`powershell -NoProfile -Command "..."` で包むと、バッククォートも解釈されて引数が変わる（T002 の REPORT 第 2 回の補足）。

機能：

- `on frame` でのトレイル色の更新。
- Studio Web と CLI でのトレイル描画。
- トレイルのグラデーション・複数色・`blend`・厚み。

## 現在の状態

- 統合ブランチ `experiment/opencode` で、指示書ベースの分業体制を試している。
- T001（経緯名のファイルと識別子の改名）：条件付き合格。`experiment/opencode` へマージした（`tasks/done/T001-rename-history-names/`）。
- T002（長い docs を削る）：第 2 回の受け入れで合格。`experiment/opencode` へマージした（`tasks/done/T002-trim-long-docs/`）。`doc-links`（`tools/CheckDocLinks.ps1`）を `full` の先頭に加えた。以降の整理で参照を書き換えるときは、これで確かめる。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
