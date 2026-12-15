---
phase: now
owner: pr
---

# T149: Web の半透明トレイル合成が sRGB 空間で行われ暗くなる不具合の修正

## 目的

Web ホストのプレビュー合成で半透明トレイル（`alpha` 合成）が線形 RGB ではなく sRGB 空間で被覆率を掛けられて暗く見える不具合を修正し、[描画の再現契約](../spec/rendering-contract.md) および Desktop・PC Mod と見た目を揃える。

## 背景と現状の事実

- [描画の再現契約 §4](../spec/rendering-contract.md) は `alpha` トレイルを線形 RGB 空間で `intensity` による source-over 合成する契約を定めている。
- Desktop の [renderer.cpp](../../hosts/desktop/renderer.cpp) は sRGB レンダーターゲットに対して線形値でトレイルを合成する。
- 一方、Web の [shaders.js](../../hosts/web/src/shaders.js) の `compositeFragment` は `surface = scene.rgb / coverage` を先に `linearToSrgb` してから `mix(halo, litSurface, coverage)` で被覆率を掛け、[renderer.js](../../hosts/web/src/renderer.js) で `gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA)` により画面へ合成している。
- 結果として、黒背景・Bloom なし・線形色 `0.4`・不透明度 `50%` のような条件で Desktop は sRGB 約 `0.48` になるのに対し Web は約 `0.33` まで暗くなる（[T02: ビューワーへの背景追加](viewer-background.md) や [T05: 内蔵作例のリボントレイル視認性調整](ribbon-trail-visibility.md) の見た目判断にも直結する）。

## やること・受け入れ条件

- [ ] Web の [shaders.js](../../hosts/web/src/shaders.js) と [renderer.js](../../hosts/web/src/renderer.js) で、半透明トレイル（および背景との合成）が線形 RGB での source-over 契約と一致するよう合成式・背景合成を修正する（`additive` トレイル・Bloom ハロー・透明背景／色背景のすべてで破綻しないこと）
- [ ] Desktop と Web の間で半透明トレイル（Bloom 無効・既知色・既知不透明度）の画素値を比較し、[描画の再現契約](../spec/rendering-contract.md) の目安（非飽和領域で各チャンネル `2/255` 以内）に収まることを確認する
- [ ] Web 実ブラウザー検証に回帰テストを追加し、Web ビルド・実ブラウザー検証・Desktop ビルドを通す
