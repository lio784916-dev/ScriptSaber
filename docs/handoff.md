# 申し送り

次の作業へ渡す現在の状態と残課題。済んだ項目は消し、100 行以内に保つ。

## 現在の成果物と検証

- Windows と PC Mod は同じ `scriptsaber.dll` を使い、Web は同じクレートから生成した `scriptsaber.wasm` を使う。ビューワーで作品・キメラ・作者 `param`・イベントを選び、Studio で本文編集、補完、断面ドラッグ、試射、AI 相談、セッション TOML の共有を行える。[アーキテクチャ](unified-runtime-architecture.md) · [Studio の編集・解析設計](studio-architecture.md)
- PC Mod は Beat Saber 1.40.8 の FPFC で、BSML 1.12.5 のメイン左ペインと Solo の Mods 内からの起動、別タブとの切替と再入場、標準曲面に対する向き、左右端と中央のレーザー照準、スイングとテンポ変更、Studio の開閉とステップ移動、保存と再適用、通常ソロの左右の外観を確認した。実ノーツ・シーク・再スタート・自然終了時のパーツイベントも確認した。[実機検証](test-harness.md)
- デスクトップの Windows 検証では、日本語の本文とファイル名、保存の往復、ライブ・バッチでの GPU 撮影を確認した。Web は Chromium の WebGL2 で配信サブパス起動、IME・履歴、入出力、SDF とプレビューを確認した。Web の試験結果は `target/web/runs/<runId>/` に保存する。[Windows](../hosts/desktop/README.md) · [Web](../hosts/web/README.md#chromium-での検証)
- 編集中の TOML と UI を含む描画シーンは `scriptsaber-app` が担当する。頂点上限や `.onFrame` の評価は独立した `scriptsaber-core` で検証する。[描画契約](rendering-contract.md) · [パーツ所属イベント](part-events.md)

## 初回配布に向けた残作業

- 統合ランタイム版の Mod ZIP と Windows 版の exe・DLL を現行手順で生成し、対象版に配置して確認する。GitHub Releases・Pages の公開と公開先での確認は本人の明示指示を待つ。[配布手順](commands.md#配布ファイルを作る)
- VR ヘッドセットでの両眼の奥行きと、曲面の端でのレーザー操作感は FPFC で判定できない。
- Windows の通常ウィンドウでの手操作と IME 候補ウィンドウの表示は自動検証の範囲外だった。
- v1 の GitHub 公開後に極座標配置へ着手する。極座標は刃の Z 軸周りで 0° を +X、90° を +Y とする。
