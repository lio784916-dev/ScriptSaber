---
phase: now
order: 3
---

# T163: Desktop（D3D11）と Web（WebGL2）のパーティクル描画・シェーダーと自動検証

## 目的

[描画の再現契約](../spec/rendering-contract.md#6-パーティクル描画と合成契約) に従い、Windows デスクトップ（Direct3D 11）と Web Studio（WebGL2）で手続き型 SDF 5 形状・`additive`/`alpha` 合成・Bloom を実装し、自動検証で描画と画素を確認する（前提：T162 完了）。

## 受け入れ条件

- [ ] `hosts/desktop` にパーティクル用 HLSL シェーダー（5 形状 SDF・`additive`/`alpha`・深度テストあり／書込なし）と動的頂点バッファ描画を実装し、スイング再生・イベント試射（`ai event noteCut` 等）でパーティクルが撮影・表示されることを `hosts/desktop/Test.ps1` で検証する
- [ ] `hosts/web` にパーティクル用 GLSL シェーダー（5 形状 SDF・2 カラーアタッチメント Bloom・`additive`/`alpha`）と WebGL2 描画を実装し、`web-build` と実ブラウザー検証（`web-harness` または Playwright）で 5 形状と左右両手・エラー 0 件を確認する
- [ ] Desktop と Web で色空間・形状・左右鏡映・イベントバーストの見た目が一致することを撮影 PNG と自動テストで確認する
- [ ] `cargo test`・`./tools/ReadBudget.ps1 -Strict`・`./tools/CheckDocLinks.ps1` をすべて通す
