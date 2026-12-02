# 申し送り

次の作業へ渡す現在の状態と残課題。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次の作業候補

整理：

- なし

不具合：

- Studio でトレイルのスムージングが効いていない。PC は観測履歴を三次 Hermite と球面 Bézier で補間して細分化するが、Studio Engine は時刻から帯を解析的に作っており、別の実装になっている。ゲームと Studio で描画が異なってよいのはポストプロセスだけのはずなので、スムージング以外のトレイルや部品の描画も共通化できていない可能性がある。PC と Studio の描画ロジックの差を洗い出し、意図的な差（ポストプロセス、`stock` の近似など）以外はコアへ寄せて共通化する。
- 未確認：PC の `blend = alpha` で固定色（単色、または `on frame` の単色更新）のとき、下にあるものを覆わず、加算合成と同じに見える疑い。`ScriptSaber/Trail` の Color パスは `頂点色 * _Color` のアルファを `OneMinusSrcAlpha` に使うが、固定色の `_Color.a` は Bloom アルファの 0 なので、`coverage` が 0 になる。gradient は `_Color.a = 1` なので影響しない。Web と CLI は `coverage = intensity` で合成するため、PC と見た目が食い違う可能性がある。TestHarness は頂点色と `_Color` を別々に比べるだけで、掛け合わせた結果は検証していない。不透明な部品の前に固定色の `alpha` トレイルを重ね、画素で確かめてから直す。

機能：

- なし

厚みは要件から外した。トレイルは平板だけにする。

## 現在の状態

- Studio の内蔵作例は `examples/` 直下の `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 本。`parameter-lab` では PC の選曲画面から全 5 型の `param` を調整できる。
- C# は `mod/`（`ScriptSaber`、`ScriptSaber.TestHarness`、`InteropSmoke`）にあり、`src/`・`tests/` は Rust だけ。ビルド出力は C# が `target/dotnet`、Cargo がルートの `target/`、WASM が `target/wasm`。
- Studio はスイング表示（eBPM 指定で上下に往復）中だけトレイルを描く。Engine が時刻から帯を解析的に作り、Web は `additive`/`alpha` を Engine の順で再生、CLI は `swing time` の 1 コマを PNG にする。`stock` は刃の全長の `plane` で近似する。
- `on frame` は `trail.<名前>.color(...)` で `plane`/`line` の色を更新できる。単色は固定 sRGB で Bloom アルファ 0、gradient は停止色にプレイヤー色の印を持てる。PC は評価例外で標準モデルへ戻り、Studio は失敗した手を基本色にする。
- 静的 `color = gradient(...)` と `on frame` の `.color(gradient(...))` は実装済み。停止色は 2〜4 個で、年齢 0 が新しい側、1 が古い側。sRGB バイトでサンプルし、停止色ごとの Bloom アルファを補間する。更新の停止色はプレイヤー色の印を持て、動的な位置は評価時に 0〜1 に収め、前の位置以上にそろえる。
- `plane`/`line` の `blend = additive|alpha` は実装済み。既定は `additive`。`alpha` は `coverage = newness * opacity` で上に重ね、Bloom は加算したまま。PC はどちらの blend も `ScriptSaber/Trail` で描き、`line` の幅は頂点シェーダーがカメラ・眼ごとに付ける。Web は premultiplied のシーン色、CLI は premultiplied バッファで合成する。トレイルは両手をまたいでメッシュ AABB 中心とカメラの距離が遠い順に描き、同距離は左手、次に定義順。PC は毎フレーム `sortingOrder` を明示する。
- TestHarness の期待値は入力からコアで導き、CLI の期待値の引数は `-RequirePixels` だけ（22 ゲート）。`customTrailMeasurements` は blend の材質・coverage・Bloom 属性・`_Color`・描画順も検証する。
- `web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
