---
phase: now
order: 8
---

# T04: Crimson Katana の反り軽減

## 目的

内蔵作例 [crimson-katana.scriptsaber](../../examples/crimson-katana.scriptsaber) の刀身の反り（現行 `.bend(-14deg, axis = y)`）が大きすぎ、中心軸から伸びるトレイルとの違和感が大きいため、反っていることは分かるがほぼ真っすぐに見える程度へ調整する。

## やること・受け入れ条件

- [ ] `blade` の `steelBody`・`glowingEdge` の曲げ角度（`.bend(...)`）を控えめな値へ調整し、トレイルとの違和感がないかプレビュー確認する
- [ ] 必要であれば説明文や関連テスト・スナップショットを同期する
- [ ] Rust テストおよび Web / Desktop での表示確認を通す
