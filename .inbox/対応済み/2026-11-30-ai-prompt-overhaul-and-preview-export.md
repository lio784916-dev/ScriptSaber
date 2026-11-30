# 旧 `saber 0.0` 構文の廃止・AI 相談プロンプト刷新・プレビュー画像書き出し指示書

## 背景と目的

実際のチャット AI（高機能モデル）に対して自然言語で複雑なセイバーデザインを依頼するテストを行った結果、以下の課題が明らかになった。

1. 初期 Rust コア試作時の暫定記法である **`saber 0.0` 簡易ブロック構文（`box { size = ... }` / `material { ... }` / `handle { ... }`）** が残っており、`Current source` の簡易記法と `DSL Rules` のプロシージャル記法（`box(x, y, z)` / `grip {}`）が矛盾して AI が構文を誤認した。また `grip` と `handle` が並存し、言語仕様自体が分かりにくくなっている。
2. 現行の AI プロンプト（`tools/Studio/web/src/sharing-format.ts`）に **コンパイルが通る完全な実例コード（Few-shot）が 1 つも無い**。
3. パーサーの暗黙制約（改行規則・コメント・`let` スコープ・引数形式・上限値）、座標系（`Z = 0` が刃元、プリミティブの中心位置）、および非対応機能（`rotate`・ループ・関数・`cone`・`circle` 等）と代替手段が明記されていない。
4. 通常のデザイン相談プロンプトに `Restore session` TOML（ソース全文の重複を含む）と内部状態（Undo/Redo・カメラ等）が毎回入り、ノイズが大きい。
5. 構文エラー時に「エラー行・診断メッセージ」だけを素早く返して修正させる導線と、3D プレビュー画像をチャット AI に渡す導線がない。

本指示書では、**① 旧 `saber 0.0` / `handle {}` 構文を先に完全廃止して言語を 1 構文へ一本化**し、そのクリーンな前提の上で **② AI プロンプト刷新**、**③ 診断修正支援＋3D プレビュー画像書き出し** を 3 段階で実施する。

各まとまりごとに「実装 → 全検証 → 独立 Astra（high）レビュー → コミット → `.local-notes/引き継ぎ.md` 更新」を完結させてから次へ進むこと。

---

## まとまり 1: 旧 `saber 0.0` 簡易ブロック構文・`handle {}` の完全廃止と一本化

### ゴール
ScriptSaber の構文を現行のプロシージャル記法（トップレベルは `let`、`blade {}`、`grip {}`、`trail {}`、`on frame {}` のみ）の 1 形式へ完全一本化し、旧 `saber 0.0` 簡易ブロック構文・`handle {}` のコード・テスト・文書参照をすべて削除・置換する。

### 今回削除・一本化する対象（迷わず削除・置換すること）
1. **パーサー・解析・評価からの旧構文削除（互換分岐を残さない）**
   - `src/syntax.rs`、`src/syntax/*.rs`、`src/analysis/*.rs` 等にある `saber 0.0` ヘッダー処理、簡易 `box { size = ... }` / `material { color = ... emission = ... }` ブロック構文、`handle { ... }` トップレベルブロックのパース・解析・評価分岐をすべて削除する。
   - 削除後、`saber 0.0` や `handle {}` を書いた入力は通常の構文エラーとして診断されること。
2. **旧構文を使っていた 3 作例のプロシージャル記法への書き換え**
   - 生成されるメッシュの形状・位置（刃は Z `[0, 700mm]`、柄は Z `[-150mm, 0]`）・材質・色・発光・Bloom アルファが従来と完全一致するよう書き換える：
     - `examples/compact-prism-core.scriptsaber`:
       ```scriptsaber
       blade {
           let body = box(52mm, 32mm, 700mm).move(z = 350mm)
       }
       ```
     - `examples/green-prism.scriptsaber`:
       ```scriptsaber
       blade {
           let body = box(52mm, 32mm, 700mm).move(z = 350mm).color(#40C080).emission(1.5)
       }
       ```
     - `examples/blade-and-handle.scriptsaber` → **`examples/blade-and-grip.scriptsaber`** へ改名（内蔵作例名・表示名も `blade-and-grip` / `Blade and Grip` に統一し、旧ファイルと旧名参照を削除）：
       ```scriptsaber
       blade {
           let body = box(52mm, 32mm, 700mm).move(z = 350mm).color(#40C080).emission(1.5)
       }

       grip {
           let body = box(65mm, 50mm, 150mm).move(z = -75mm).color(#C06030).emission(0.5)
       }
       ```
       （※ 変数の公開名や最小記法が現行パーサー規則と厳密に合うか確認し、全テストで頂点・色・発光・Bloom が期待どおりであることを検証すること。）
3. **旧形式テスト・文書・参照の置換**
   - Rust コアテスト、`tests/InteropSmoke`、`tools/Studio`（Engine・CLI・Web・WebHarness・Desktop）、`tools/TestHarness` に残る `saber 0.0` / `box { size = ... }` / `handle {}` / `blade-and-handle` をすべて現行プロシージャル記法および `blade-and-grip` へ更新し、旧簡易記法専用テストは削除する。
   - `README.md`、`docs/pc-mod.md`、`docs/rendering-contract.md`、`docs/development-roadmap.md`、`docs/studio-cli.md`、`docs/studio-web.md`、`docs/windows-interop.md` 等から `saber 0.0` 簡易記法や `handle {}` の説明を削除し、単一の現行プロシージャル記法へ統一する（`docs/concept.md` の初期構想アーカイブ記述のみ歴史的文脈としてそのまま残してよい）。

### 検証
- Rust コア（WSL Debug/Release・Windows x64 Release）、`InteropSmoke`、Studio workspace（WSL/Windows）、Desktop 単体テスト、`studio-wasm` Release（`-D warnings`）、Web 型検査・単体テスト・Vite ビルド、WebHarness（WSL・Windows 両方）がすべて合格すること。
- `scriptsaber-core` の変更を含むため、Windows DLL を再ビルドして Beat Saber 1.40.8 FPFC Solo の既存代表ケース（Etched Saber 等）の回帰確認を行うこと（`AGENTS.md` の PC 版実機検証手順に従う）。

---

## まとまり 2: AI 相談プロンプトの抜本刷新（検証済み実例・厳密仕様・ノイズ削減）

### 1. コンパイル検証済み実例（Few-shot）の組み込みと単一ソース保証
- 現行の `scriptsaber-core::open()` で **警告・エラーゼロでコンパイルが通る、短く明快な完全ファイル実例を 2〜3 本**プロンプトに組み込む（全体が長大になりすぎないサイズに収める）。
  - **例 1（最小構成・座標系の基準が分かる例）**: `blade` と `grip` に `box` / `cylinder`・`.move(z = ...)`・`material()` を使い、`Z = 0` が刃元・`+Z` が刃先・`−Z` が柄側であることが一目で分かる構成。
  - **例 2（曲線押し出し・先細り・表面材質・`on frame` の実用構成）**: `path2`・`cubicTo`・`lineTo`・`close()`・`extrude(..., endScale = ...)`・`matcap`・`texture.noise`・`.normalMap(...)`・`trail {}`・`on frame` を組み合わせた、実際に通る完全な構成（円錐や先細り形状の表現パターンも分かること）。必要に応じて 2 本に分け、合計 2〜3 本とする。
- **テストによる常時検証（必須）**: プロンプトに含めるすべての Few-shot 実例は、自動テストで実際に `scriptsaber-core::open()`（または `studio-engine` の解析・評価）に通し、**診断 0 件・メッシュ生成成功**であることを検証すること。プロンプト文字列と実装が将来ズレるのを防ぐため、検証対象とプロンプト出力が同じ実例ソースを参照する構造にする。

### 2. 現行パーサーと 100% 一致する「厳密な DSL ガイド」への置換
- 必ずまとまり 1 完了後の現行実装（`src/syntax.rs`、`src/syntax/*.rs`、`src/analysis/*.rs`、`docs/rendering-contract.md`）を直接確認し、**推測を一切混ぜず実装の事実のみ**を簡潔にまとめること。
- 必須記載項目：
  1. **トップレベル構造と厳密な文法・書式ルール**:
     - トップレベル要素は `let`、`blade {}`、`grip {}`、`trail {}`、`on frame {}` のみ。バージョンヘッダー（`saber 0.0` / `saber 1.0` 等）は書かない。
     - メソッドチェーンや式の途中改行の可否（現行パーサーで実際に通る書き方・落ちる書き方を正確に確認して記載）。
     - コメント記法（`//`）。
     - `let` 宣言のスコープとルール（トップレベルでの材質・色・テクスチャ定義、`blade {}` / `grip {}` 内での `let` によるメッシュ生成が自動で描画対象になること、再代入可否、`delete <name>` の扱い）。
     - 関数・メソッドの正確なシグネチャ（位置引数・名前付き引数・省略可能引数・単位・許容値域：`emission` `0..=8`、`endScale` `0 < s <= 1`、`repeat` `1..=256`、`width` `0 < w <= 90deg` 等）。
     - 上限（片手あたり同時存在メッシュ最大 32、合計頂点最大 20,000、1 断面のサンプル最大 512 点）。
  2. **座標系とジオメトリ生成の仕様**:
     - ローカル座標は `XY` が断面、`+Z` が刃先、`−Z` が柄、`Z = 0` が刃元（握り境界）。
     - `box(x, y, z)` と `cylinder(radius, length)` は原点中心・軸は Z（刃は `.move(z = length / 2)`、柄は `.move(z = -length / 2)` 等で配置）。
     - `path2(...). ... .close()` の押し出し `extrude(length, endScale = ...)` は `Z = 0` から `+Z` へ伸び、`endScale` は XY 原点基準で先端を縮小。自己交差のない単純多角形が必要。
     - 標準的な寸法の目安（刃長 700〜1000 mm 程度、柄長 140〜180 mm 程度）。
  3. **非対応機能と代替手段の明記**:
     - ループ（`for` / `while`）、ユーザー定義関数、`.rotate(...)` 等の回転 API、`cone(...)`、`circle(...)`、ブール演算、`meta {}`、`param`、`handle {}`、`context.swingSpeed` は**存在しない**ことを明記。
     - 代替手段の例：円錐・先細り円柱は閉じた円形近似 `path2`（`cubicTo` 等）＋ `extrude(..., endScale = ...)` で表現する。

### 3. プロンプト構成の整理とノイズ削減
- `Updated .scriptsaber` モードのプロンプト構成を、AI が最も読みやすい順に整理する：
  1. 役割と対象ファイル名
  2. `## Request`（ユーザーの依頼）
  3. `## Required Reply Format`（完全な `.scriptsaber` を単一の ```` ```scriptsaber ```` コードブロックで返す契約）
  4. `## Current Diagnostics`（**診断エラーがある場合のみ**、行番号・列番号・メッセージ・該当行抜粋をここに配置。まとまり 3 と整合）
  5. `## ScriptSaber DSL Reference`（厳密ルール・座標系・非対応機能）
  6. `## Verified Examples`（コンパイル検証済みの完全サンプル 2〜3 本）
  7. `## Current Source`（現在の本文を**重複なく 1 回だけ**記載）
- **`Updated .scriptsaber` モードでは、`## Restore session`（TOML スナップショット）および不要な内部状態（Undo/Redo・カメラ詳細等）をプロンプトに含めないこと。**（TOML 共有は `Session TOML` タブで引き続き利用できる）。
- `Studio logical commands` モードでは、コマンド適用に必要な `currentRevision`・カーソル・停止位置・表示設定の最小コンテキストを維持しつつ、やはり `## Restore session` TOML によるソース 2 重掲載は避けること。
- ※ `studio-engine` の既存 CLI コマンド `ai-context` の後方互換（CLI テストや `docs/studio-cli.md` が `Restore session` を前提としている箇所）を確認し、CLI 契約を壊さずに Web/Desktop プロンプト側から重複 TOML を取り除くか、明確な境界で分離すること。

---

## まとまり 3: 診断エラー修正支援と 3D プレビュー画像のコピー／PNG 保存

### 1. 診断エラー時の修正プロンプト自動支援
- 現在の文書に 1 件以上の診断エラーがある状態で `AI Prompt` を生成する場合：
  - 各診断について **行番号・列番号・エラーメッセージ** に加え、**現在の本文から該当行（可能なら前後 1 行または該当行そのもの）を抜粋**して `## Current Diagnostics` セクションに分かりやすく並べる。
  - ユーザーの依頼欄（`Request to AI`）が空欄かつ診断エラーが存在する場合は、既定の依頼文を「上記の診断エラーをすべて解消し、意図した形状・材質を保った有効な `.scriptsaber` 全文を返してください（Fix the diagnostics above...）」に自動で切り替える。依頼欄に入力がある場合はユーザー依頼と診断の両方を含める。
- `AI Prompt` タブ表示時・Refresh 時に最新ソースと最新診断を同じリビジョンから取得する。

### 2. 3D プレビュー画像のコピー／PNG 保存
- ユーザーが現在の 3D プレビュー画像をチャット AI に直接添付できるよう、**PNG 保存（Save PNG）** と **画像コピー（Copy image）** を提供する。
- 配置は既存レイアウトを崩さない最小追加とする（例：プレビューヘッダーまたは `AI / Share` の `AI Prompt` タブ内のボタン列）。メインレイアウト（左エディター・右縦長プレビュー・下部診断）と `style.css` の構造は維持する。
- **描画品質・技術契約**：
  - WebGL2 キャンバスから画像を取り出す際、描画バッファが空（真っ黒／透明）にならないよう、スナップショット取得直前に同一コンテキストで 1 フレーム確実に描画してから取り出すこと。
  - 背景グリッドまたは暗背景色を含めた「画面で見ているのと同じ見た目」の Opaque PNG として書き出すこと（透明背景でチャット画面の白背景に溶けて見えなくなるのを防ぐ）。
  - クリップボード画像書き込み（`navigator.clipboard.write` + `ClipboardItem`）が利用できない環境ではエラーで落とさず、PNG ダウンロードを案内するかフォールバック動作を明確に通知する。
  - **Web 版（WASM）と Windows ローカル版（WebView2 Desktop）の両方**で PNG 保存が正常動作すること。
  - 外部ネットワーク通信ゼロ、WebGL バッファ再転送 0 の不変条件を維持する。

---

## 今回削除・一本化する対象 / 今回は触らない非対象

### 削除・一本化する対象
- `saber 0.0` ヘッダー、簡易ブロック構文（`box { size = ... }` / `material { ... }`）、`handle {}` のパーサー・解析・評価分岐および専用テスト。
- `examples/blade-and-handle.scriptsaber`（`examples/blade-and-grip.scriptsaber` へ置換し旧ファイルを削除）。
- `tools/Studio/web/src/sharing-format.ts` の旧 `CURRENT_DSL_GUIDE` と、`Updated .scriptsaber` プロンプト内の重複ソース（`Restore session` TOML 混入）。

### 今回は触らない非対象
- **DSL への新機能追加**（`.rotate(...)`、`circle(...)`、`param`、ループ等）
- **Studio Web のメインレイアウト刷新や `style.css` / `main.ts` の大規模リファクタリング**
- **外部 AI API への直接通信・API キー設定 UI の追加**（外部通信ゼロを厳守）
- **GitHub への `git push`・GitHub Pages 設定**

---

## 検証・受け入れ条件（全体）

1. **構文一本化の検証**: `saber 0.0` や `handle {}` が構文エラーとなるテスト、および書き換えた 3 作例が従来どおりの形状・色・発光・Bloom を生成することのテスト（FPFC 実機回帰含む）。
2. **検証済み実例の自動テスト**: プロンプトに含まれるすべての Few-shot 実例が `scriptsaber-core::open()` でエラー 0・有効メッシュ生成となることをテストで保証する。
3. **プロンプト単体テスト**:
   - `Updated .scriptsaber` モードで、検証済み実例・厳密ルール・座標系・非対応機能が含まれ、`Restore session` TOML やソース 2 重掲載が含まれないこと。
   - 診断エラーがある場合に、行番号・メッセージ・該当行抜粋および修正向け既定依頼が生成されること。
4. **3D プレビュー画像書き出し検証**:
   - WebHarness（WSL Chromium および Windows ネイティブ Chromium）に、刷新後プロンプトの検証と、3D プレビュー PNG 保存の検証（有効な PNG ヘッダー、非空サイズ、セイバー描画画素が存在し背景が透明抜けしていないこと）を追加し、全件合格すること。書き出された PNG を目視確認する。
5. **全体回帰とレビュー**:
   - Rust コア、`InteropSmoke`、`tools/Studio` workspace、`tools/Studio/desktop`（単体＋Windows 実ウィンドウ統合テスト）、`studio-wasm` Release（`-D warnings`）、Web 型検査・Node 単体テスト・Vite 本番ビルド、関連ドキュメントがすべて合格すること。
   - 各まとまりごとに独立 Astra（high）レビューに合格してコミットし、全 3 まとまり完了後に本ファイルを `.codex-inbox/対応済み/` へ移動すること。
