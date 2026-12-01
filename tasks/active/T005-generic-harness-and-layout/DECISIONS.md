# DECISIONS <ID>

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

## D1（S1）表面の期待値を S1 で組み立てる
- 判断：SPEC 設計 3 の表面プロパティの期待値を `SurfaceExpectation`（`SurfaceObservation.cs`）として S1 で実装し、`observed.expectedParts[].surface` を最初から埋める。
- 理由：`expectedParts[].surface` は設計 5 の結果 JSON の一部であり、S4 で JSON の形を変えると同じ利用側を 2 回直すことになる。期待値は `MeshSurface` だけから決まる純粋な計算で、S4 の照合もこれを使える。
- 影響範囲：`SurfaceObservation.cs`（追加のみ）、`SaberExpectation.cs`。S4 では観測値との照合とゲートだけを足す。

## D2（S2）旧観測型と依存ゲートをまとめて消す
- 判断：`MeshObservation` を基底とする旧観測型（刃・柄・名前付き部品）は同じ基底を共有するため、S2 で `PartObservation` への置き換えと同時に、それらに依存する旧ゲート（`leftReplacementShown` などの刃・柄・名前付き部品・`bladeProfile`）と `BladeProfileExpectation`・`EtchedSaberExpectation`（`CylinderExpectation`・`NamedMeshExpectation` を含む）を削除する。材質・画素・速度色のゲートと CLI 引数の整理は PLAN どおり S3・S6 で行う。
- 理由：旧観測型は 1 つの基底クラスに依存しており、分割して残すと半端な状態でコンパイルが通らない。SPEC の「削除・一本化の対象」に挙げられた型・ゲートをまとめて消す方が、途中のコミットにも死んだコードを残さない。
- 影響範囲：`tests/ScriptSaber.TestHarness/` の観測型、`MotionCapture.cs` のゲート、`HarnessRun.cs` の `observed`（`expectEtchedSaberFull` を削除）。S3〜S5 で新しいゲートを追加する。

## D3（S2）表面と縞の測定を S4・S5 まで `PartObservation` から呼ぶ
- 判断：`SurfaceObservation` と `GripStripeProbe` は S2 では `PartObservation` から直接呼び、結果を `parts[].surface`・`parts[].stripes` に記録する（`handle` という名前で縞を選ぶ Etched 専用の仮置き）。
- 理由：S2 で旧観測型を消すと両クラスが未使用になる。PLAN は縞の測定を S5 まで `PartObservation` 側に仮置きしてよいとしている。表面も同じ扱いにして、未使用コードを残さない。
- 影響範囲：`PartObservation.cs`。S4 で表面、S5 で縞を汎用の判定に置き換える。

## D4（S3）`Common.ps1` の結果検査を最小限に置き換える
- 判断：`Common.ps1` から旧期待値の組み立て関数と、削除した観測型に依存する検査を同時に削除し、`requirePixels`・入力 SHA-256・ゲートの整合だけを見る検査に置き換える。部品ごとの寸法・材質・表面・画素の照合（設計 6）は S6 で書く。
- 理由：S3 で結果 JSON から `expectedColor` などの旧フィールドが消えるため、旧検査を残すと参照できない関数と死んだ分岐が残る。設計 6 の検査は S6 の作業で、そのとき `Assert-BladePixels` を再び使う。
- 影響範囲：`Common.ps1`、`Complete-Case` の引数、`Resident.ps1` の要求 JSON。実機の実行は S7 まで行わない。

## D5（S4）`parts[].surface` の形
- 判断：表面設定のある部品の `surface` は `{ observed, expected, matches }` とし、`observed` は 14 個のプロパティ値、`expected` は設計 3 の期待値、`matches` はその照合結果にする。表面設定のない部品は `surface` を `null` にし、`materialShader` で `ScriptSaber/Surface` でないことを確かめる。
- 理由：設計 5 は「観測値・期待値・`matches`、または `null`」とだけ定めており、PowerShell の検査（設計 6）が必要とする 3 つの情報をそのまま置ける形にするのが最小。
- 影響範囲：`SurfaceObservation.cs`、`PartObservation.cs`。S6 の PowerShell 検査はこの形を読む。

## D6（S5）縞の結果に `requiredPairs` を記録する
- 判断：`parts[].stripes` に、設計 4 の合格条件「測定できた組が `min(6, 周期の総数)` 組以上」の下限を `requiredPairs` として記録する。
- 理由：設計 6 の PowerShell 検査は `pairs` が合格条件を満たすことを確かめるが、周期の総数は結果 JSON のメッシュ UV からは分からない。C# の `matches` だけに頼らず、同じ条件を CLI 側でも数値で確かめられるようにする。
- 影響範囲：`StripeProbe.cs` の `StripeMeasurement`。設計 5 が列挙する項目に 1 つ足すが、`matches` の意味は変えない。

## D7（S6）`CheckDocLinks.ps1` でコードブロックを除外する
- 判断：`tools/CheckDocLinks.ps1` は、インラインコードに加えて fenced code block の中の `](…)` をリンクとして扱わないようにし、パスに無効な文字が含まれるリンクは「missing file」として記録する（例外で止めない）。
- 理由：S6 の完了条件である `doc-links` が、本タスクの SPEC.md の A11 のコマンド（fenced block 内の `[/\\](BeatSaberMod|…`）をリンクと誤認し、`Test-Path` の例外で終了コード 1 になっていた。ツール自身のコメントも「コード内のリンクは例」としている。`full` を通すために必要で、文書ツール内の小さな修正に収まる。
- 影響範囲：`tools/CheckDocLinks.ps1`。検査対象の Markdown は変えない。

## D8（S11）手動の WASM ビルド例は `CARGO_TARGET_DIR` で出力先を分ける
- 判断：`docs/studio-cli.md` の WASM ビルド例から `--target-dir target` を外す代わりに、`$env:CARGO_TARGET_DIR = 'target\wasm'` を設定する。
- 理由：SPEC は「WSL の Cargo と Windows の Cargo が同じ `--target-dir` を共有しない」ことを求め、A11 は `--target-dir target` という文字列を禁じている。`--target-dir target\wasm` も A11 の文字列を含むため、環境変数で出力先を分ける。
- 影響範囲：`docs/studio-cli.md` の WASM ビルド例だけ。`build-wasm.mjs` は S12 で `target/wasm` を渡す。

<!-- 書式
## D1（S2）<短い題>
- 判断：
- 理由：
- 影響範囲：<ファイル・挙動>
-->
