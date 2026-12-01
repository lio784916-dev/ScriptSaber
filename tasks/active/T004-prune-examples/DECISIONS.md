# DECISIONS T004

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

<!-- 書式
## D1（S2）<短い題>
- 判断：
- 理由：
- 影響範囲：<ファイル・挙動>
-->

## D1（S2）`green-prism` を読むテストの移し先

- 判断：作例ごと・用途ごとに次の移し先を選んだ。
  - `tests/box_saber.rs`：柄を持たない固定色の刃（`#40C080`・発光 1.5）を確かめるため、旧 `green-prism` と同じ内容をテスト内のインライン入力 `FIXED_BLADE` に置いた。`blade-and-grip` は柄を持ち、`build_handle` が `None` になる検証を弱めるため使わない。テスト名は `prism_definitions_keep_their_meshes_and_materials` に変えた。
  - 内蔵作例の切り替え・開き直し（`wasm/src/tests.rs`、`desktop/src/session/tests.rs`、`desktop/tests/window.rs`、`web/tests/host.test.mjs`、`web/tests/sharing.test.mjs`）：`blade-and-grip`。同じ緑の刃を含み、切り替えの相手として内容は問わないため。
  - `engine/src/session.rs` のステップ案内テストと `tests/cli.rs` の `check` テスト：`compact-prism-core`。最小の正常入力で足り、作例固有の値に依存しないため。
  - `web/harness/section-drag-scenarios.mjs` の前後処理：`compact-prism-core`。開き直しの相手で内容を問わないため。
  - `web/harness/bloom-scenarios.mjs` の `bloom-fixed-color`：`blade-and-grip`。刃が同じ固定色 `#40C080` で、Bloom の対象として等価なため。PNG 名は `bloom-blade-and-grip.png` に変えた。
  - `web/harness/surface-scenarios.mjs` の `basic-lighting-emission`：インライン入力。柄を含むと発光 0 でも柄が黒くならず、「全前景画素が黒」の判定を満たせないため、旧 `green-prism` と同じ柄なしの本文を `fixedBlade` として持たせた。保存名は `surface-fixed-lit` に変えた。
- 理由：SPEC 設計 3 の目安のうち、`blade-and-grip` で柄が計測の邪魔になる箇所だけインライン入力にした。
- 影響範囲：上記のテストと WebHarness シナリオ。検証する不変条件は変えていない。

## D2（S2）`example!` マクロの引数

- 判断：`example!` の第 2 引数を削除し、ID からファイル名を作る。
- 理由：SPEC 設計 2 で ID とファイル名を一致させたため、パスの指定が不要になった。
- 影響範囲：`tools/Studio/engine/src/session/examples.rs`。内蔵作例の追加は `example!("<ID>")` だけで済む。

## D3（S3）Etched の期待値を 1 本化する

- 判断：`New-EtchedSaberExpectation` は常に全体作例の期待値（`expectEtchedSaberFull = $true`、刃 `#2863AD`・発光 1、4 部品）を返す。C# の `EtchedSaberExpectation` は `Motion`・`Full` を持たず、`body`・`rib` とも実測速度で色を補間する。
- 理由：SPEC 設計 4。全体スイッチは Static・Motion の検査をすべて含むため、単独経路を残すと同じ判定を二重に維持することになる。
- 影響範囲：`-ExpectEtchedSaberFull` の判定内容は変えていない。ゲート集合は基点と同じ 12 個（`bladeProfile` と、静的な 4 部品・リブ・本体・表面・柄の縞の 11 個）で、D3 の結果 JSON ですべて `true` を確認した。`GripStripeProbe.cs` は変更していない。

## D4（S4）`etched-saber-static`・`etched-saber-motion` を読むテストの移し先

- 判断：作例ごと・用途ごとに次の移し先を選んだ。
  - `tests/static_scene.rs`：4 部品の順序・材質・境界を `etched-saber` で確かめる。期待値は全体作例の値（刃 `#2863AD`・発光 1、口金 `#C7A67A`・発光 1）に変えた。
  - `src/native.rs` の ABI テスト：`etched-saber`。期待値は `definition.meshes()` から作るため、作例の変更は材質値の書き換えだけで済む。
  - `src/native/frame_api.rs`：更新 1 件のフレームプログラムと、フレームプログラムを持たない定義が要る。1 件のほうは旧 `etched-saber-motion` と同じ形（刃本体とリブ、リブだけを更新）のインライン入力 `RIB_MOTION`、プログラムなしのほうは `compact-prism-core`。
  - `tests/frame.rs`：同じ 2 つの用途に `RIB_MOTION` と `compact-prism-core`。旧 `etched-saber-static` と `etched-saber-motion` の形状・材質を比べる `motion_sample_keeps_the_static_geometry_and_materials` は、比較そのものが目的のため削除した（SPEC の許可事項）。
  - `src/native/surface_api.rs`：全体作例と `MOTION` の形状を比べる部分を削除した。欠けたサーフェス記録の検証はインライン入力で既に同じ不変条件を確かめているため、`MOTION` を使う重複した確認を削除した。
- 理由：形や材質を固定したい検証は `etched-saber` の実際の値に合わせ、更新件数やプログラムの有無だけが目的の検証はインライン入力にした。
- 影響範囲：上記のテスト。削除した比較以外の不変条件は変えていない。

## D5（S4）内蔵作例の並び

- 判断：`compact-prism-core`、`blade-and-grip`、`etched-blade`、`etched-saber` の順にした。
- 理由：SPEC 設計 2 の並び（単純なものから複雑なものへ）。ID とファイル名が一致する。
- 影響範囲：Studio の `examples`／`example NAME`、Web の **Built-in example**。Web の初期選択は `etched-saber` のまま。
