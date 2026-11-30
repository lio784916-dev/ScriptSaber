# SPEC T000 Studio CLI の `check` にトレイル一覧を加える

> **記入例。** テンプレートの使い方を示すためのもので、実行しない。タスク ID の採番でも数えない。

- タスクブランチ：`task/T000-studio-check-trails`
- 基点コミット：`<hash>`（記入例のため未記入）
- 元の文書：なし

## 目的

Studio の `check` は、成功時に生き残ったメッシュの名前だけを返す。トレイルが必須ブロックになったので、`trail` の束縛も同じ応答で確認できるようにする。AI 相談や CLI の利用者が、保存前にトレイル構成の誤りに気づけるようにするためである。

## 設計

- `Session::check()` の成功時の JSON に `trails` を加える。
  - 値は配列で、`trail` ブロックで生き残った束縛を、コアの `SaberDefinition::trails()` の順に並べる。
  - 各要素は `{"name": <束縛名>, "kind": "stock" | "plane" | "line"}`。
- `meshes` の形式と並び順は変えない。
- パラメーター（`duration` など）は今回出さない。
- `kind` の文字列化の書き方は実装に委ねる。ただし、`TrailKind` から文字列への対応は 1 か所にまとめる。

## インターフェース

`check` の成功時の標準出力が次のように変わる。失敗時の出力は変えない。

```json
{"meshes":["blade.body","blade.rib","grip.handle","grip.collar"],"trails":[{"name":"standard","kind":"stock"}]}
```

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `tools/Studio/engine/src/session/authoring.rs` | `Session::check()` に `trails` を加える |
| `src/lib.rs` | `TrailDefinition::name()`、`kind()`、`TrailKind` を読むだけ。変更しない |
| `tools/Studio/tests/cli.rs` | `check_lists_surviving_meshes_from_the_current_buffer_in_source_order` の期待値に `trails` を加える。トレイルの順序と種類を確かめるテストを追加する |
| `tools/Studio/tests/cli/engine_actions.rs` | `check` の出力を `meshes` のフィールドで参照している。変更は不要の見込み |
| `docs/studio-cli.md` | 「`check`」の節（成功時の JSON の例と説明）を更新する |
| `examples/design/etched-saber.scriptsaber` | テストで使う作例。`stock` を束縛している。変更しない |

## 変更範囲

- 変更してよい：`tools/Studio/engine/src/session/authoring.rs`、`tools/Studio/tests/cli.rs`、`docs/studio-cli.md`
- 新規作成してよい：なし

## 削除・一本化の対象

- なし

## 触らないもの

- `scriptsaber-core`（`src/`）、Studio Web（`tools/Studio/web/`）、WASM の ABI、`diagnostics`・`steps`・`render` の出力。

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：`check` の成功時の JSON に `trails` キーを加えることだけ
- 依存の追加：なし
- データの削除：なし
- テストの変更（削除・期待値の変更）：`check_lists_surviving_meshes_from_the_current_buffer_in_source_order` の期待 JSON に `trails` を加えることだけ（`meshes` の期待値は変えない）

## 制約

- 出力は 1 行の JSON のまま（既存の `serde_json` の出力方法に合わせる）。

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | Etched Saber の作例で `check` が `"trails":[{"name":"standard","kind":"stock"}]` を返す | 更新した `check_lists_surviving_meshes_from_the_current_buffer_in_source_order` |
| A2 | `plane` と `line` を含み、途中で `delete` した本文で、生き残った束縛だけがソース順に返る | 新規テスト `check_lists_surviving_trails_in_source_order` |
| A3 | `meshes` の内容と失敗時の出力は従来と同じ | `studio-test` 全体の合格 |
| A4 | 文書の例と説明が実装と一致する | `docs/studio-cli.md` の「`check`」の節を目視 |
| A5 | 整形と lint が通る | `studio-lint` |

## 検証レベル

- 最終確認：`full`（追加なし）
- 実機（`device`）：不要（PC Mod と DLL に変更がない）

## 実装ルール（このタスク固有）

- なし
