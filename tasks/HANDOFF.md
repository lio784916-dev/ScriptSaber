# 申し送り

タスクをまたいで次の指示書セッションへ渡すこと。指示書セッションと受け入れセッションが更新する。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次のタスク候補

整理（新体制の試運転に向く）：

- **長い docs を削る。** 対象は `docs/studio-cli.md`、`studio-architecture.md`、`studio-web.md`、`development-roadmap.md`、`studio-vision.md` の「現在できることと残っていること」。特定の作例とバイト位置を使った手順、マイルストーンのチェックリスト、README と重複する現状説明を減らす。`studio-vision.md` の完成像と確認手順は残す。
- **作例を整理する。** `examples/design/` をなくして `examples/` に平置きする。Etched 系の段階作例（`etched-blade`、`-static`、`-motion`、`design/etched-saber`）を見直す。参照は約 35 ファイル。
- **ハーネスの作例専用部分を汎用化する。** 対象は `-ExpectEtchedSaberStatic`、`Motion`、`Full` のスイッチと `EtchedSaberExpectation.cs`、`GripStripeProbe.cs`。汎用の期待値指定に寄せる。
- **C# を 1 か所にまとめる。** `src/` で Rust と混在している `src/BeatSaberMod`、`src/Interop`、`src/Unity`、`src/Shaders` をまとめる。`src/BeatSaberMod/.gitignore` はルートの `.gitignore` に一本化する。
- **ビルド出力を一本化する。** `target/`、`tools/Studio/target`、`tools/Studio/desktop/target` を `target/` にそろえる。`npm run build:wasm` と desktop の既定の出力先も対象。
- **WSL で Web を検証する前提を COMMANDS.md に書く。** T001 の受け入れで指摘した。`web-test`・`web-harness` を WSL で動かすには、`wasm32-unknown-unknown` ターゲットと、Playwright の Chromium が使う OS ライブラリー（`playwright install-deps chromium`）が要る。T001 では実装セッションが OS ライブラリーを `apt-get` で入れた（DECISIONS の D1）。COMMANDS.md は `rustup target add` を実装セッションで禁じているが、OS パッケージの扱いは書いていない。実装セッションが環境を準備してよい範囲を、あわせて決める。

機能：

- `on frame` でのトレイル色の更新。
- Studio Web と CLI でのトレイル描画。
- トレイルのグラデーション・複数色・`blend`・厚み。

## 現在の状態

- 統合ブランチ `experiment/opencode` で、指示書ベースの分業体制を試している。
- T001（経緯名のファイルと識別子の改名）：条件付き合格。`experiment/opencode` へマージした（`tasks/done/T001-rename-history-names/`）。進行中のタスクはない。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
