# マイルストン B2：ステップ実行・旧版表示・2D 断面ドラッグ・由来強調の仕上げと総合検証

Studio Web 版のマイルストン B2（ステップ実行、読み取り専用の旧版表示、2D 断面表示とベジェ制御点ドラッグ、由来ハイライト）の本体実装・UI 構成・契約単体テスト（27/27）・既存 WebHarness（54/54）は直近のコミットで組み込み済みである。

今回は **実装済みの骨格と契約を維持したまま、エッジケースの仕上げ・B2 向け WebHarness シナリオの追加・両環境総合検証・Astra 独立レビュー・文書同期** を実施して B2 を完了させる。

---

## 1. 実装済みであり維持すること（固定する骨格・契約）

1. **Engine プロトコル・2D 座標計算契約**
   - `tools/Studio/web/src/protocol.ts`（`SectionControl` の完全型定義、`StepsResponse`、`BeginDragResponse` / `PreviewDragResponse` / `CommitEditResponse`、`formatStepCommand` / `formatBeginDragCommand` / `formatPreviewDragCommand` / `formatCommitEditCommand` / `formatCancelEditCommand`）
   - `tools/Studio/web/src/section2d-math.ts`（`resolveViewMode`、`computeSectionViewport`、`mmToSvg` / `svgToMm`、10 mm 格子 `computeGridLinesMm`、`controlAxisEditability`、`controlSourceRanges`、`describeControlReadonlyReason`）
   - Node 22 の型ストリップ実行（`node --test`）を維持するため、`protocol.ts` と `section2d-math.ts` では erasable TypeScript 構文と `import type` のみのローカル参照を保つこと。
2. **2D 断面ビュー・ステップ操作・エディター強調のインターフェース**
   - `tools/Studio/web/src/section2d.ts`（`Section2dView`：10 mm 格子・開/閉輪郭・ベジェ接線・編集可/不可ハンドル・ドラッグラッチと rAF コアレッシング・読み取り専用理由とソースジャンプ）
   - `tools/Studio/web/src/step-controls.ts`（`StepControls`：ステップ移動・`3D | 2D | Split` 自動/手動切替・旧版バナー）
   - `tools/Studio/web/src/editor.ts`（`stepHighlightField` / `provenanceHighlightField`、`setStepHighlight`、`setProvenanceHighlight`、`jumpToRange`、`applyExternalEdit`）
3. **DOM・`data-testid` 契約（`tools/Studio/web/index.html`）**
   - モード切替：`preview-mode-group`、`preview-mode-3d`、`preview-mode-2d`、`preview-mode-split`
   - 旧版バナー・2D 断面：`stale-banner`、`section-2d-pane`、`section-2d-meta`、`section-2d-coords`、`section-2d-svg`、`section-2d-notice`、`section-2d-jump`、`section-control`
   - ステップ操作：`step-controls`、`step-first`、`step-prev`、`step-select`、`step-next`、`step-last`
   - アプリ状態属性：`studio-app` の `data-stop`、`data-displayed-revision`、`data-stale`
4. **今回やらないこと（非対象）**
   - 3D キャンバス上でのメッシュのクリック選択（3D ピッキング）
   - B3 対象機能（AI 相談・貼り付け、TOML エクスポート/インポート UI、GitHub Pages 公開ワークフロー）
   - Bloom シェーダー

---

## 2. Codex に委任する仕上げ・検証範囲

### 2.1 境界ケースの点検と仕上げ修正
実装済みコード（`main.ts`、`editor.ts`、`section2d.ts`、`step-controls.ts`、`style.css`）を点検し、不備や取りこぼしがあれば修正する。特に以下を重点確認すること：
- **2D 制御点ドラッグの堅牢性**
  - Etched Saber 停止 4 で `control1 = (-15mm, 8mm)` を X 方向に `+3 mm` ドラッグして `control1 = (-12mm, 8mm)` へ確定したとき、変更範囲以外のバイト列・空白・コメントが保持され、1 回の Undo／Redo で本文と 2D/3D 表示が完全に戻ること（`Split` モード時は 3D 形状もドラフトで追従すること）。
  - ドラッグ中に Escape やポインタキャンセルが起きた場合、履歴を増やさず確定本文と表示が元に戻ること。
  - クリックだけ（移動しきい値未満）の操作では `commit-edit` を走らせず、履歴を増やさないこと。
  - 片軸のみ編集可／両軸編集不可（式や共有束縛）のハンドルをクリック・ドラッグしたとき、編集不可軸の書き換えは起きず、理由の案内と参照元ソース範囲の強調／ジャンプが機能すること。
- **ステップ移動・固定構図の維持**
  - 停止 1〜6（未閉鎖→閉鎖断面）では `auto` モードで 2D 断面が見やすく表示され、停止 7 以降で 3D プレビューへ切り替わること。
  - 停止 13（`blade.guide` あり）→ 停止 14（`delete guide`）の間を移動した際、カメラの拡大率・中心・角度が変わらず同じ構図で `guide` の出現と消失を確認できること。
- **旧版（`stale`）表示と回復**
  - 最初の操作から評価が止まる編集（例：先頭付近の構文破壊）を行ったとき、3D/2D プレビューを消さず直前の有効版を読み取り専用で保ち、`stale-banner` を表示し、編集可能なはずの 2D ハンドルも読み取り専用として扱うこと。
  - 旧版表示中にステップ移動ができ、元のエラーを修正すると現在の版の停止要求へ自動復帰し、再び 2D ドラッグ等の編集が可能になること。
- **IME・編集中との競合安全**
  - IME 変換中やエディターでの連続タイピングと 2D ドラッグ／ステップ移動が競合しても、古い版に対する編集や Undo 履歴の破壊が起きないこと。

### 2.2 WebHarness B2 シナリオ追加と総合検証
既存の 54 ゲートをすべて維持したまま、WebHarness に B2 の中核不変条件を検証する簡潔で重複のないシナリオを追加する（既存シナリオへ無理なく統合するか、コンパクトな `b2-scenarios.mjs` を新設する）：
1. **ステップ実行と `delete guide` 比較**：Etched Saber で停止 4/6（2D 断面表示・閉鎖前後）→ 停止 7（3D 押し出し）→ 停止 13/14（`guide` 消失、構図不変・画素変化）と `Split` モード表示を確認。
2. **2D 断面制御点ドラッグと 1 回 Undo/Redo**：停止 4 で `control1` を `(-15mm, 8mm)` → `(-12mm, 8mm)` へドラッグ確定し、ダウンロード本文の該当数値のみが置換されること、Undo 1 回・Redo 1 回で本文・2D・3D が完全復元されること、キャンセル時に履歴が増えないことを検証。
3. **式／共有束縛コントロールの読み取り専用と由来強調**：式または共有束縛を使った断面座標が編集不可として描画・拒否され、ソース強調とジャンプが動作することを検証。
4. **旧版表示と回復**：編集エラーで旧版（`stale-banner` 表示・2D 読み取り専用・旧版ステップ移動）へ遷移し、修正後に現在版へ復帰することを検証。

検証コマンド：
- `tools/Studio/web`：`npm run typecheck`、`npm test`、`npm run build`
- `tools/Studio`：WASM Release ビルド（`-D warnings`）および Studio workspace の Rust テスト（変更がある場合、または全体の確認として Linux / Windows x64）
- WebHarness：**WSL Chromium** および **Windows ネイティブ Chromium** の両方で全ゲート合格し、`runId` ごとに `result.json`、`done.json`、`harness.log`、ファイル一覧を照合したうえで、新規・主要 PNG を目視確認する。

### 2.3 独立レビュー・文書同期・締め作業
1. 独立した新規 **Astra（high）** に B2 全体の差分（実装・テスト・ハーネス・不要コードの有無）をレビューさせ、指摘があれば解消して再承認を得る。
2. 以下の文書を B2 の実装内容と同期する：
   - `docs/studio-web.md`
   - `docs/studio-architecture.md`
   - `docs/studio-vision.md`
   - `docs/development-roadmap.md`
3. 変更をコミットし、本指示書を `.codex-inbox/対応済み/` へ移動し、`.local-notes/引き継ぎ.md` を更新する。
