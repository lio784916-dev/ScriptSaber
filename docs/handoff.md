# 申し送り

次の作業へ渡す現在の状態と残課題。済んだ項目は消し、100 行以内に保つ。

## 現在の成果物と検証

- Windows と PC Mod は同じ `scriptsaber.dll` を使い、Web は同じクレートから生成した `scriptsaber.wasm` を使う。作品選択と調整は自動保存され、ソースタブで本文編集・補完・断面操作・セッション TOML の共有ができる。[アーキテクチャ](unified-runtime-architecture.md) · [編集・解析設計](studio-architecture.md)
- 共通 UI は `crates/app/src/ui/theme.rs` の配色・寸法・同梱フォント、`views/*.rs` の画面宣言、`engine.rs` / `painter.rs` のレイアウト・ヒット判定・メッシュ生成で構成する。同梱 TTF/OTF は `ttf-parser` で読み取り、ビルド時に差し替えられる。画面はフォルダー型タブ、連結セグメント、見出し付き `group(...)` を使う。[アーキテクチャ](unified-runtime-architecture.md#アプリの画面構成)
- PC Mod の専用画面は 3 ペイン、Solo 選曲中はクイックタブ。TestHarness はペインごとの曲面・照準・展示との距離、Mod 無効時の標準描画、有効化後のカスタム描画、派生版の復元と Reset を検証する。[実機検証](test-harness.md)
- デスクトップの Windows 検証では、日本語の本文とファイル名、保存の往復、ライブ・バッチでの GPU 撮影を確認した。Web は Chromium の WebGL2 で配信サブパス起動、IME・履歴、入出力、SDF とプレビューを確認した。Web の試験結果は `target/web/runs/<runId>/` に保存する。[Windows](../hosts/desktop/README.md) · [Web](../hosts/web/README.md#chromium-での検証)
- 編集中の TOML と UI を含む描画シーンは `scriptsaber-app` が担当する。頂点上限や `.onFrame` の評価は独立した `scriptsaber-core` で検証する。[描画契約](rendering-contract.md) · [パーツ所属イベント](part-events.md)
- Rust ワークスペースは `crates/{core,app,ffi}` に統一し、ルート `Cargo.toml` を仮想ワークスペースとして全スクリプト・文書のパス参照を同期済み。内蔵作例の定義は `crates/app/src/authoring/session/examples.rs` の 1 ソースに集約し、`InteropSmoke` は製品 Mod の `ScriptSaberNative.cs` を共有、テスト・ハーネスは `crates/core/tests/fixtures/` 等の専用フィクスチャで `examples/` の具体名・件数から分離済み（`tests/examples.rs` が全作例の診断ゼロを動的に検証）。
- v1 造形 DSL 刷新（`segments`・`lathe`・原点基準変換チェーン・`.scale`/極座標 `.move`/`.rotate(pivot = center)`・`.bend`/`.twist`/`.flat()`・`merge`/`.radial`/`.linear`/`.mirror`・展開前頂点予算診断・`get`/`bounds` 頂点数と 80% 警告・`merge` 元内訳）と AI ワークフロー（`AI` タブ、`capture size`/`focus z=`/`isolate` 等）を実装・実 AI 試運転済み。[v1 造形 DSL 仕様](geometry-dsl.md)
- プレビュー操作刷新（横ドラッグ長軸回転・縦ドラッグ前後回転・ホイール／VR スティック上下ズーム・AI 撮影後の構図保持と「視点リセット」ボタン・ソースタブのステップ対象単独表示「対象のみ」トグル）と PC Mod のプレイヤー色追従（`GetOverrideColorScheme` 尊重・曲中動的色変更追従）を実装し、Rust・Desktop・Web Chromium・C# / `InteropSmoke`・Beat Saber FPFC（`-MenuCheck Save -ColorOverride`）で横断検証済み。
- 公式内蔵作例を新 5 本（`Pro`・`Astral Hilt`・`Crimson Katana`・`Moonflower`・`Pulse Reactor`、すべて診断 0 件・刃長 1 m・プレイヤーカラー対応）へ刷新し、`PackMod.ps1` の `UserData/ScriptSaber/` 重複同梱を廃止。Web 配布ページを「起動時から枠内でライブ Studio が見え、外側にダウンロード導線・導入手順・AI ガイドを置く」構成へ整備し、`README.md` をエンジニア専用ガイドへ刷新済み（`main` 統合・`push` 済み）。
- プレビューを作り直した（T-118〜T-125）。Studio・Viewer・VR が同じ合成器とオービットカメラ（FOV 38°、ピッチで距離不変、ポインター方向ズーム）を使い、内容は `content_kind`（Active / Preview）で通常プレイと分離する。VR は正面 0.55 m に模型を置き、専用画面で「手持ち／ポインター」を切り替えて両手にセイバーを持てる。材質は照明ありが既定で、`.unlit()` で発光のみ。環境光は 3 ホスト共通の半球近似で、PC だけ鏡面にゲームの `NotesReflection` を使う（ゲームにステージごとの反射はない）。公式作例は発光部を `.unlit()`、柄を暗めに調整済み。[描画契約](rendering-contract.md) · [実機検証](test-harness.md)
- 初回公開方針を `v0.1.0` 先行公開（実運用で問題がないことを確認するまで `v1.0` 宣言・後方互換保証を行わず、`v1.0` 後に地盤固めを経て拡張へ進む）へ改訂し、PC Mod・TestHarness の版を `0.1.0` に統一。Web トップページ内の「ダウンロードと導入」「AI でつくる」から `releases.json` 経由で直接 ZIP を入手できるようにし、BSManager の Mod タブへの ZIP ドロップ導入（実機確認済み）と使い方をまとめた `guide.html` を追加。Web の言語切替をページ側の `JP / EN` ボタンへ統合した（訪問数カウントなし）。
- `v0.1.0` の初回公開を完了（GitHub リポジトリを Public 化、GitHub Releases `v0.1.0` に PC Mod ZIP と Windows アプリ ZIP を公開、GitHub Pages の Web Studio・直接ダウンロード・`guide.html` の公開確認済み）。

## 次のフェーズと残課題

- **当面の最優先（`v0.x` 実運用検証）**：公開版への実ユーザーからのフィードバックを集め、不具合や使いにくさを解消する。十分な実運用で問題が出ないことを確認するまで `v1.0` 宣言・後方互換保証は行わない。
- **`v0.x` 期間の地盤固め（実運用の不具合対応を優先して並行）**：Rust の CI とリリース自動化を整えたうえで、精読予算（1 クレートの本体＋テスト 200KB 以内）に沿って `crates/core` を定義型・3D 造形・フレーム評価・構文解析・補完解析へ、`crates/app` から 2D UI キットと画面なしセッションを切り出す。続いて ABI を単一ソースから C/C#/JS へ生成し、Clippy の禁止規則・フレーム評価ゼロアロケーション・予算超過を CI で検査する。境界内の実装は 1 クレート 1 タスクで `gpt-6.2-sol / low` に委任する。実測値（12/12）は core 755KB、app 約 890KB、TestHarness 374KB。[開発ロードマップ](development-roadmap.md#開発中に守る設計方針)
- **Beat Saber 他バージョンへの対応**：`releases.json` の `mods` に対応版 Mod ZIP を追加する。利用者の要望に応じて地盤固めとは別に進める。
- **`v1.0` 宣言後**：資材対応と将来構想（ノーツ・カメラ・プラットフォーム／ライティング）へ進む。[将来構想](future-vision.md)
- VR ヘッドセットでは、3 ペインの視認性（文字の読みやすさと左右の見渡しやすさ）、立体視でのパネルと正面展示の奥行き、スティック（左右回転・上下ズーム）とレーザー縦ドラッグの操作感、正面の模型の位置と大きさ、手持ちで振ったときの見え方と操作の邪魔にならないこと、金属の映り込みを手動確認する。
- Windows の通常ウィンドウでの手操作と IME 候補ウィンドウの表示は自動検証の範囲外だった。
