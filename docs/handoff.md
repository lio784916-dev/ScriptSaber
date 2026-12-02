# 申し送り

次の作業へ渡す現在の状態と残課題。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次の作業候補

整理：

- なし

不具合：

- PC と Studio の描画差（ロードマップの初回リリースへの段階 1）。ゲームと Studio で異なってよいのは、Bloom などのポストプロセス、`stock` の近似、合成スイングの入力、CLI の CPU 描画だけとする。次の順に直す。
  1. トレイルの「姿勢履歴 → 補間 → 細分化 → 断面・年齢・強度」をコアへ移す。PC は C# の `TrailCurve.cs` と `SaberTrailVisual.cs` の補間・細分化に代えて、C ABI 経由でこれを使う。投影行列とビューポートはホストが数値で渡す。
  2. Studio Engine は時刻から合成した姿勢列を同じコア API に渡す。解析的な帯の生成（`tools/Studio/engine/src/session/scene.rs`）と、Web・CLI の重複した幾何計算を削除する。
  3. Web の部品描画を PC に合わせる。表面設定のない部品は簡易照明（`surface-shader.ts` の `shadePlain`）をやめて PC と同じ照明なしの単色にし、裏面カリングを有効にする。発光と色空間の条件差は実機で確かめる。
- `tools/Studio/web/src/dsl-reference.ts` が実装とずれている。実装済みの `param` を未対応に挙げ、`on frame` のトレイル色更新を未対応としている。形状寸法を「リテラル」と書いているが、数値式も受け付ける。

機能：

- v1 の言語範囲（段階 2）。決定済み：版を宣言しないファイルは永久に v1、左手は既定で X 鏡映（未実装）。未決：入力サイズ上限を製品間で揃える（PC Mod だけが 64 KiB、コアと Studio にはない。64 KiB に揃える案）。円錐と回転（`.rotate` は未実装）は作例づくりと並行して足す。

厚みは要件から外した。トレイルは平板だけにする。

## 現在の状態

- Studio の内蔵作例は `examples/` 直下の `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 本。`parameter-lab` では PC の選曲画面から全 5 型の `param` を調整できる。
- C# は `mod/`（`ScriptSaber`、`ScriptSaber.TestHarness`、`InteropSmoke`）にあり、`src/`・`tests/` は Rust だけ。ビルド出力は C# が `target/dotnet`、Cargo がルートの `target/`、WASM が `target/wasm`。
- Studio はスイング表示（eBPM 指定で上下に往復）中だけトレイルを描く。Engine が時刻から帯を解析的に作り、Web は `additive`/`alpha` を Engine の順で再生、CLI は `swing time` の 1 コマを PNG にする。`stock` は刃の全長の `plane` で近似する。
- `on frame` は `trail.<名前>.color(...)` で `plane`/`line` の色を更新できる。単色は固定 sRGB で Bloom アルファ 0、gradient は停止色にプレイヤー色の印を持てる。PC は評価例外で標準モデルへ戻り、Studio は失敗した手を基本色にする。
- 静的 `color = gradient(...)` と `on frame` の `.color(gradient(...))` は実装済み。停止色は 2〜4 個で、年齢 0 が新しい側、1 が古い側。sRGB バイトでサンプルし、停止色ごとの Bloom アルファを補間する。更新の停止色はプレイヤー色の印を持て、動的な位置は評価時に 0〜1 に収め、前の位置以上にそろえる。
- `plane`/`line` の `blend = additive|alpha` は実装済み。既定は `additive`。`alpha` は `coverage = newness * opacity` で上に重ね、Bloom は加算したまま。PC の `alpha` は材質の `_Color.a` を 1 にして、固定色と `on frame` の単色更新でも頂点の被覆率を使う。Bloom アルファは UV で別パスに渡す。PC はどちらの blend も `ScriptSaber/Trail` で描き、`line` の幅は頂点シェーダーがカメラ・眼ごとに付ける。Web は premultiplied のシーン色、CLI は premultiplied バッファで合成する。トレイルは両手をまたいでメッシュ AABB 中心とカメラの距離が遠い順に描き、同距離は左手、次に定義順。PC は毎フレーム `sortingOrder` を明示する。
- TestHarness の期待値は入力からコアで導き、CLI の期待値の引数は `-RequirePixels` だけ（22 ゲート）。`customTrailMeasurements` は blend の材質・coverage・Bloom 属性・`_Color`・描画順も検証する。白い不透明部品の前の黒い平板を FPFC で測り、固定色と単色更新の `alpha` は source-over の画素判定に合格した。黒の `additive` とトレイルなしでは部品は白のままだった。
- `web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
