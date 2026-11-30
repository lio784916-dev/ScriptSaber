# 申し送り

タスクをまたいで次の指示書セッションへ渡すこと。指示書セッションと受け入れセッションが更新する。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次のタスク候補

整理（新体制の試運転に向く）：

- **長い docs を削る。** 対象は `docs/studio-cli.md`、`studio-architecture.md`、`studio-web.md`、`development-roadmap.md`、`studio-vision.md` の「現在できることと残っていること」。特定の作例とバイト位置を使った手順、マイルストーンのチェックリスト、README と重複する現状説明を減らす。`studio-vision.md` の完成像と確認手順は残す。
- **作例を整理する。** `examples/design/` をなくして `examples/` に平置きする。Etched 系の段階作例（`etched-blade`、`-static`、`-motion`、`design/etched-saber`）を見直す。参照は約 35 ファイル。
- **ハーネスの作例専用部分を汎用化する。** 対象は `-ExpectEtchedSaberStatic`、`Motion`、`Full` のスイッチと `EtchedSaberExpectation.cs`、`GripStripeProbe.cs`。汎用の期待値指定に寄せる。
- **経緯名のファイルを改名する。** `tools/Studio/web/harness/b2-*.mjs`・`b3-*.mjs`、`tests/compact_prism.rs`、`tests/path2_extrusion.rs` を、中身に合った名前にする。
- **C# を 1 か所にまとめる。** `src/` で Rust と混在している `src/BeatSaberMod`、`src/Interop`、`src/Unity`、`src/Shaders` をまとめる。`src/BeatSaberMod/.gitignore` はルートの `.gitignore` に一本化する。
- **ビルド出力を一本化する。** `target/`、`tools/Studio/target`、`tools/Studio/desktop/target` を `target/` にそろえる。`npm run build:wasm` と desktop の既定の出力先も対象。

機能：

- `on frame` でのトレイル色の更新。
- Studio Web と CLI でのトレイル描画。
- トレイルのグラデーション・複数色・`blend`・厚み。

## 現在の状態

- 統合ブランチ `experiment/opencode` で、指示書ベースの分業体制を試している。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
