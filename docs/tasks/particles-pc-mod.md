---
phase: now
order: 4
---

# T164: PC Mod のパーティクル描画・公式作例・TestHarness 実機検証

## 目的

PC Mod（Beat Saber 全対応版）でパーティクルを最大 2 ドローコール・演奏中ゼロ確保で描画し、公式作例と TestHarness 実機検証を通じて Desktop・Web・PC Mod の 3 ホスト一致を完成させる（前提：T163 完了）。

## 受け入れ条件

- [ ] Unity シェーダー（手続き型 SDF 5 形状・Linear/Gamma 実行時色空間対応・RGB＋A=`bloom`・`additive`/`alpha`）を追加し、シェーダーバンドルをビルドする
- [ ] `mod/ScriptSaber/Sabers/` およびビューワー展示・手持ちプレビューへ、演奏中ゼロ確保のパーティクル描画（`additive`/`alpha` 別最大 2 ドローコール、Mod 無効時は描画・更新なし）を組み込む
- [ ] `examples/` の 1 作例へパーティクルを導入する（`space = world` で振った軌道上に残り、低初速・減衰・サイズ／不透明度フェードでゆらめきながら消える表現。既存作例への追加か新規作例か、および見た目調整は着手時に確認し、`README.md`・`hosts/desktop/README.md` 等を同期する）
- [ ] Beat Saber 実機（TestHarness FPFC）で演奏中スイング放出・カット時バースト・メニュー展示・手持ちプレビュー・演奏中ヒープ確保 0・Desktop/Web との見た目一致を確認し、全対応版のビルド・`-Smoke`・`ReadBudget -Strict` を通す
