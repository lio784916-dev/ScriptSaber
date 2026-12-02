# 申し送り

次の作業へ渡す現在の状態と残課題。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次の作業候補

整理：

- なし

不具合：

- なし

機能：

次の順に実装する。仕様は人と合意済み。対象は `plane` と `line` だけで、`stock` に新機能を書いたら読み込みエラーにする。

1. トレイルのグラデーション。`gradient(0 #FF0000, 0.3 #FFFF00, 1 #0000FF)` のように、位置付きの停止色を 2〜4 個書く。
   - 軸は年齢で、新しい側が 0、古い側が 1。位置は 0〜1 で、前の位置以上にする。補間は既存の sRGB の `mix` の規則に従う。
   - 停止色には `context.playerColor` も書ける。Bloom アルファは停止色ごとに既存の規則（プレイヤー色は `clamp(emission, 0, 1)`、固定色は 0）で決め、色と同じく補間する。
   - `on frame` の更新にも `.color(gradient(...))` を書ける。位置には動的な値を使える。
2. トレイルの `blend`。`additive`（既定）と `alpha` の 2 種類。`alpha` の Bloom は加算と同じ規則にする。

厚みは要件から外した。トレイルは平板だけにする。

## 現在の状態

- 作例は `examples/` 直下の `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 本で、Studio の内蔵作例も同じ 4 件。
- C# は `mod/`（`ScriptSaber`、`ScriptSaber.TestHarness`、`InteropSmoke`）にあり、`src/`・`tests/` は Rust だけ。ビルド出力は C# が `target/dotnet`、Cargo がルートの `target/`、WASM が `target/wasm`。
- Studio はスイング表示（eBPM 指定で上下に往復）中だけトレイルを描く。Engine が時刻から帯を解析的に作り、Web は加算で再生、CLI は `swing time` の 1 コマを PNG にする。`stock` は刃の全長の `plane` で近似する。
- `on frame` は `trail.<名前>.color(...)` で `plane`/`line` の色を更新できる。更新色は固定 sRGB、Bloom アルファ 0。PC は評価例外で標準モデルへ戻り、Studio は失敗した手を基本色にする。
- TestHarness の期待値は入力からコアで導き、CLI の期待値の引数は `-RequirePixels` だけ（22 ゲート）。
- `web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。
- 作業は原則として、opencode 経由の薄いスクリプト `tools/ai.ps1` + `tools/ai-opencode.jsonc` で安い作業モデルへ委任する（AGENTS.md の「安い作業モデルへの委任」）。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
