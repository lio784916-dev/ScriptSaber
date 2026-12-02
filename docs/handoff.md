# 申し送り

次の作業へ渡す現在の状態と残課題。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次の作業候補

整理：

- `mod/ScriptSaber/SaberVisual.cs` の `GradientStops` は、`on frame` のグラデーション更新を受けるたびに配列を 3 つ確保する。トレイルごとに再利用するバッファへ置き換え、フレームごとの GC 確保をなくす。

不具合：

- なし

機能：

- なし

厚みは要件から外した。トレイルは平板だけにする。

## 現在の状態

- 作例は `examples/` 直下の `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 本で、Studio の内蔵作例も同じ 4 件。
- C# は `mod/`（`ScriptSaber`、`ScriptSaber.TestHarness`、`InteropSmoke`）にあり、`src/`・`tests/` は Rust だけ。ビルド出力は C# が `target/dotnet`、Cargo がルートの `target/`、WASM が `target/wasm`。
- Studio はスイング表示（eBPM 指定で上下に往復）中だけトレイルを描く。Engine が時刻から帯を解析的に作り、Web は `additive`/`alpha` を Engine の順で再生、CLI は `swing time` の 1 コマを PNG にする。`stock` は刃の全長の `plane` で近似する。
- `on frame` は `trail.<名前>.color(...)` で `plane`/`line` の色を更新できる。単色は固定 sRGB で Bloom アルファ 0、gradient は停止色にプレイヤー色の印を持てる。PC は評価例外で標準モデルへ戻り、Studio は失敗した手を基本色にする。
- 静的 `color = gradient(...)` と `on frame` の `.color(gradient(...))` は実装済み。停止色は 2〜4 個で、年齢 0 が新しい側、1 が古い側。sRGB バイトでサンプルし、停止色ごとの Bloom アルファを補間する。更新の停止色はプレイヤー色の印を持て、動的な位置は評価時に 0〜1 に収め、前の位置以上にそろえる。
- `plane`/`line` の `blend = additive|alpha` は実装済み。既定は `additive`。`alpha` は `coverage = newness * opacity` で上に重ね、Bloom は加算したまま。PC は `ScriptSaber/Trail` の 2 パス、Web は premultiplied のシーン色、CLI は premultiplied バッファで合成する。トレイルは両手をまたいでメッシュ AABB 中心とカメラの距離が遠い順に描き、同距離は左手、次に定義順。PC は毎フレーム `sortingOrder` を明示する。
- TestHarness の期待値は入力からコアで導き、CLI の期待値の引数は `-RequirePixels` だけ（22 ゲート）。`customTrailMeasurements` は blend の材質・coverage・Bloom 属性・`_Color`・描画順も検証する。
- `web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。
- 作業は原則として、opencode 経由の薄いスクリプト `tools/ai.ps1` + `tools/ai-opencode.jsonc` で安い作業モデルへ委任する（AGENTS.md の「安い作業モデルへの委任」）。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
