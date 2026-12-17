---
phase: future
label: 1. ノーツ
---

# T11: ノーツの実装

## 着手時期

複数ドメイン同居の整理・先行リファクタリング（[T165](multi-domain-architecture.md)）の後（揺れ物検討 T10 は外部資材導入時へ保留。[最終ビジョン](../vision.md#2-拡張の方向性と段階的ロードマップ)）。

## 目的

[最終ビジョン](../vision.md#81-ノーツreader) に基づき、単一のノーツスクリプトで Beat Saber の通常ノーツ・ボム・チェイン・アークの外観を定義・描画できる Reader 処理系、PC Mod 連携、および Studio プレビューを実装する。

## 確定設計（合意済み）

- **ファイル形式と独立設定**：専用拡張子 `.scriptnote`（`UserData/ScriptSaber/Notes/` 等に配置）。PC Mod はセイバーとは独立した `notesEnabled` トグルを持ち、無効時はノーツ用ゲームフックを一切当てない（Chroma / Vivify 譜面と共存）。
- **座標系・ブロック構成**：中心原点、標準ノーツ外寸 `500mm` 立方体（`±250mm`）、`-Z` をプレイヤー側正面、`+Y` を上、`+X` を右とする。`arrow` は `+Y` 基準で 1 回記述し、ゲーム側のカット方向回転へ自動追従する。未定義ブロックはゲーム標準へフォールバック（最低 1 ブロック必須）。
  - **段階導入**：まず通常ノーツ（`note`・`arrow`・`dot`）＋ボム（`bomb`）で遊べる状態を作り、同仕様のままチェイン（`chainHead`・`chainLink`）・アーク（`arc`：レンダリング属性のみ）を続けて追加する。破片（Debris）は当面ゲーム標準を使用する。
- **固定上限（大量ノーツの GPU 負荷対策）**：1 ブロックあたり最大 8 メッシュ、1 種別あたり最大 2,000 頂点。ソースサイズ・`param`・フレーム上限はセイバーと共通。共通調整（`adjust`）は `scale`（`0.5..=1.5`、当たり判定不変）＋ `param.<名前>` から開始する。
- **色・個体変数・最小ボード核**：
  - `context.noteColor` はプレイヤー色および Chroma 譜面の個体別カスタム色を自動追従する。
  - 段階 1 の入口でフレーム評価を「**曲共通の最小ボード核（連続スロット配列 `game.*` / `event.*`）** ＋ **対象固有ローカルコンテキスト（セイバー `saber.*` / ノーツ `note.approach`・`hand`・`lane`・`layer`・`direction`）**」の 2 層へ分離し、将来の `timeline.*` / `input` ポート追加へ後方互換に接続できる土台を作る（フルボード・ボードリンカ・Board UI は演出フェーズで導入）。
- **GPU Instancing 互換の `.onFrame`**：更新対象を `self.color(...)`・`self.emission(0..=8)`・`self.scale(0.1..=2.0)`（見た目のみ）に限定し、PC Mod はメッシュ種別ごとの `DrawMeshInstanced` でドローコールを抑える。

## 段階的な実装計画

1. **段階 1（最小ボード核＋`.scriptnote` コア）**：`model`・`lang`・`analysis`・`frame` に最小ボード核（`Board` / `Local` 分離）と `.scriptnote`（`note`・`arrow`・`dot`・`bomb`）を実装する
2. **段階 2（C ABI・Studio テストベンチ）**：Desktop / Web にノーツ用テストベンチ（4×3 レーン飛来プレビュー・種別切替・Chroma 任意色テスト・`approach` 確認）を追加する
3. **段階 3（PC Mod 第 1 段階・実機検証）**：全対応版の `Game/` 接点・`notesEnabled` 独立切替・Chroma 色追従・`DrawMeshInstanced` 描画・公式ノーツ作例・TestHarness 実機検証を行う
4. **段階 4（チェイン・アーク拡張）**：`chainHead`・`chainLink`・`arc` を同仕様・同 Instancing 基盤へ追加し実機検証する

## 受け入れ条件

- [x] ノーツスクリプト仕様・個体ローカル変数・最小ボード核の方針を合意する
- [ ] 共通コア（最小ボード核・解析・造形・評価）、PC Mod（複数 Beat Saber 版の `Game/` 接点＋GPU Instancing 描画）、Studio テストベンチを段階的に実装する
- [ ] 公式ノーツ作例を用意し、Desktop / Web / PC Mod（TestHarness 実機検証含む）で再現性と負荷を確認する
