# 申し送り

次の作業へ渡す現在の状態と残課題。履歴ではなく現在の状態を書く。済んだ項目は消す。100 行以内に保つ。

## 人の判断待ち

- なし

## 次の作業候補

整理：

- **軽微な整理事項。** `mod/ScriptSaber.TestHarness/MotionCapture.cs`・`StripeProbe.cs`・`SurfaceObservation.cs`、`tools/BuildSurfaceShader.ps1`、`tools/Studio/web/src/surface-shader.ts`、`tools/TestHarness/Run.ps1` に付いた UTF-8 の BOM を外す。`ScriptSaber.sln` 5 行目と `tools/BuildSurfaceShader.ps1` 10 行目の二重のバックスラッシュを単一にそろえる。あわせて、入力を開けないときの `handSpeedsDiffer` を `false` にするかを決める（今は `true`）。

不具合：

- **実機の判定がときどき不合格になる。** `examples/blade-and-grip.scriptsaber` で `allFramesCustomTrails`・`customTrailMeasurements` が不合格になることがある（最後のサンプルで `tipLine` が `rendererShown: false`・`sampleCount: 1`。harness `b5eb114845f849b6a4186eddae43615b`、`6018f1e588f94374b321a8fa68bd6398`）。再実行では合格する。

機能：

- `on frame` でのトレイル色の更新。
- トレイルのグラデーション・複数色・`blend`・厚み。

## 現在の状態

- 作例は `examples/` 直下の `compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の 4 本で、Studio の内蔵作例も同じ 4 件。
- C# は `mod/`（`ScriptSaber`、`ScriptSaber.TestHarness`、`InteropSmoke`）にあり、`src/`・`tests/` は Rust だけ。ビルド出力は C# が `target/dotnet`、Cargo がルートの `target/`、WASM が `target/wasm`。
- Studio はスイング表示（eBPM 指定で上下に往復）中だけトレイルを描く。Engine が時刻から帯を解析的に作り、Web は加算で再生、CLI は `swing time` の 1 コマを PNG にする。`stock` は刃の全長の `plane` で近似する。Windows ローカル版（`desktop-test`）での再生は未確認。
- TestHarness の期待値は入力からコアで導き、CLI の期待値の引数は `-RequirePixels` だけ（22 ゲート）。
- `web-test`・`web-harness` はリポジトリのルートの PowerShell から `wsl.exe --cd ... bash -lc '...'` で実行する。
- 作業は原則として、opencode 経由の薄いスクリプト `tools/ai.ps1` + `tools/ai-opencode.jsonc` で安い作業モデルへ委任する（AGENTS.md の「安い作業モデルへの委任」）。
- それ以前の経緯は `.local-notes/引き継ぎ.md`（ローカルのみ、凍結）にある。
