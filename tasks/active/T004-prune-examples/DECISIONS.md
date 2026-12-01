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
