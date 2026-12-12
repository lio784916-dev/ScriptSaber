# v1 造形 DSL 仕様（形状・変換・変形・複製結合）

ScriptSaber v1 のメッシュ造形システム（`blade` / `grip` ブロック内）の言語契約・数式・上限・診断規則を定める。構文解析と静的評価を `scriptsaber-lang`、形状生成を `scriptsaber-geometry` で共有し、PC Mod・Windows・Web の 3 ホストで同一の頂点・法線・UV・インデックスを再現する。[描画・形状の再現契約](rendering-contract.md) · [開発ロードマップ](development-roadmap.md)

## 1. 全体の 3 層モデル

造形操作は次の 3 層で構成し、メソッドチェーンは **左から書いた順にセイバーローカル座標の原点 `(0, 0, 0)` 基準で** 適用する。

1. **生成（基本形状＋分割数）**：`box`、`cylinder`、`cone`、`sphere`、`tube`、`torus`、`path2.extrude`、`path2.lathe`
2. **変換・変形**：`.scale`、`.move`（直交・極座標）、`.rotate`（既定は原点、`pivot = center` で AABB 中心）、`.bend`、`.twist`、`.flat`
3. **複製・結合（1 メッシュ化）**：`merge`、`.radial`、`.linear`、`.mirror`

汎用 CSG、汎用 3D ベベル、`extrude` の面取り、`sweep` / `loft`、および汎用 `repeat` ループ構文は v1 の対象外とする。

## 2. 形状と分割数（`segments`）

### 既存形状への `segments` 追加

すべて名前付き省略可（正の整数定数）。範囲外・非整数は読み込み診断エラーとする。

| 構文 | 追加引数 | 範囲 | 既定値 | 備考 |
| --- | --- | --- | ---: | --- |
| `box(x, y, z, segments = 1)` | `segments` | `1..=64` | `1` | Z 方向の分割数（`.bend` / `.twist` 用） |
| `cylinder(radius, length, segments = 32)` | `segments` | `3..=64` | `32` | 円周分割数（`6` で六角柱など） |
| `cone(radius, length, segments = 32)` | `segments` | `3..=64` | `32` | 円周分割数（`4` で四角錐など） |
| `tube(outerRadius, innerRadius, length, segments = 32)` | `segments` | `3..=64` | `32` | 円周分割数 |
| `sphere(radius, segments = 32, rings = 16)` | `segments`, `rings` | `3..=64`, `3..=32` | `32`, `16` | 経度・緯度分割数 |
| `torus(majorRadius, tubeRadius, axialRadius = tubeRadius, segments = 32, tubeSegments = 16)` | `segments`, `tubeSegments` | `3..=64`, `3..=32` | `32`, `16` | 主円・管断面分割数 |
| `path2(...).cubicTo(..., segments = 24)` | `segments` | `2..=64` | `24` | 曲線 1 区間のサンプル数（断面全体の上限 512 点は維持） |
| `outline.extrude(length, endScale = 1, segments = 1)` | `segments` | `1..=64` | `1` | Z 方向の側面分割数（`.bend` / `.twist` 用） |

### 回転体 `lathe`

既存の `path2` を **`.close()` しない開いた輪郭** として使い、各点の `(x, y)` を `(半径 r, 高さ z)` とみなして Z 軸まわりに 360° 回転する。

- 構文：`outline.lathe(segments = 32)`（`segments`: 整数 `3..=64`、既定 32）。
- 輪郭の制約：
  - `.close()` 済みのパスを `lathe` に渡すと診断エラー（逆に未 `.close()` のパスを `extrude` に渡すのも診断エラー）。
  - サンプル数は 2 点以上（`path2` 全体で最大 512 点）、連続する同一座標は不可。
  - 全点で `r >= 0`（負の半径は診断エラー）。全点が `r == 0`（体積ゼロ）または全区間長が 0 は診断エラー。
  - 同じ `z` で `r` だけが変わる水平線分（鍔・段付きグリップの肩）を許可する。
- 端点の閉鎖：
  - 始点または終点で `r == 0` なら軸上の極点へ扇状につなぐ。
  - 始点または終点で `r > 0` なら、その高さ `z` に平坦な円盤キャップを自動生成して閉じたソリッドにする。
- 法線とハードエッジ：
  - `lineTo` の頂点および輪郭の始点・終点では隣り合う区間ごとに頂点と法線を分離し、段差の角を鮮明に保つ。
  - `cubicTo` の区間内部のサンプル点では、隣接区間の法線を平均して正規化し滑らかな曲面を作る。
  - 輪郭の進行方向（`z` 増加・減少）に応じて外向き法線と時計回り巻き順を一貫させる（`z` 増加方向を標準とし、輪郭の符号付き断面積で外向きを判定・統一する）。
- UV：`U = i / segments`（+X から +Y へ一周、`U = 0` と `U = 1` に継ぎ目頂点）、`V` は輪郭始点から終点までの累積弧長を全弧長で正規化した `0..=1`。自動キャップは円柱の端面と同じ `(0.5 + x/(2r), 0.5 + y/(2r))`。
- Studio の 2D 断面表示：開いた `path2` または `lathe` ステップ選択時は、2D 断面ビューを **R–Z 平面**（横軸 `R`、縦軸 `Z`）として表示し、数値リテラルの制御点をドラッグ編集できる。

## 3. 原点基準の変換と変形

メッシュは生成された頂点配列に対して、チェーンに書かれた順に各操作を `f64` で適用し、出力を `f32` に丸める。各ステップで非有限値・ゼロ長法線・三角形の縮退を検査する。

### `.scale`

- 構文：`.scale(factor)` または `.scale(x = ..., y = ..., z = ...)`（1〜3 軸、省略軸は `1`）。
- 値域：正の有限無次元数（`<= 0` や非有限は診断エラー）。
- 計算：位置は `(sx * x, sy * y, sz * z)`、法線は `(nx / sx, ny / sy, nz / sz)` を正規化（逆転置）。

### `.move`（直交・極座標）

- 直交構文：`.move(x = ..., y = ..., z = ...)`（既存と同じ、1〜3 軸の有限長さ）。
- 極座標構文：`.move(radius = ..., angle = ..., z = ...)`（`radius` と `angle` は一組で必須、`z` は省略可。`x` / `y` との混在は診断エラー）。
  - Z 軸周りで `0deg` が `+X`、`90deg` が `+Y`：`dx = radius * cos(angle)`、`dy = radius * sin(angle)`。
  - 位置だけを加算し、部品の向きは変えない。

### `.rotate`

- 構文：`.rotate(x = ..., y = ..., z = ..., pivot = center)`（軸は 1〜3 個必須、`pivot` は省略可で識別子 `center` のみ受理）。
- 適用順：1 回の呼び出し内の複数軸は固定セイバー軸で **X → Y → Z**（`Rz · Ry · Rx`）。
- 回転中心：
  - `pivot` 省略時：セイバー原点 `(0, 0, 0)` まわりに位置と法線を回転する。
  - `pivot = center` 指定時：その時点のメッシュの頂点 AABB 中心 `c = (min + max) / 2` まわりに位置を回転し、法線を回転する。
- 既存仕様からの移行：未リリース仕様のため旧「移動後原点基準」の互換分岐は残さず、既存作例・テストは `.rotate(...).move(...)` または `pivot = center` へ一括移行する。

### `.bend`

- 構文：`.bend(angle)` または `.bend(angle, axis = x | y)`（`axis` 省略時は `x`、`angle` は有限角度で `-180deg <= angle <= 180deg`）。
- 動作：現在のメッシュの Z 範囲 `[z_min, z_max]`（長さ `L = z_max - z_min`）を対象に、`z = z_min` を固定端として `+Z` 方向に進むにつれ、`axis` 方向（`+X` または `+Y`）へ合計 `angle` だけ円弧状に曲げる。`angle == 0deg` または `L == 0` は無変換。
- 数式：`theta = angle (rad)`、`k = theta / L`、`R = 1 / k`。曲げ軸成分を `u`、直交水平成分を `v`、`s = z - z_min`、`phi = k * s` とする。
  - 全頂点で `d = 1 - k * u > 1e-4` を要求する（曲率中心を超えて裏返る場合は診断エラー）。
  - 位置：`u' = R - (R - u) * cos(phi)`、`v' = v`、`z' = z_min + (R - u) * sin(phi)`。
  - 法線（逆転置）：`(nu', nv', nz') = normalize(nu * cos(phi) + (nz / d) * sin(phi), nv, -nu * sin(phi) + (nz / d) * cos(phi))`。

### `.twist`

- 構文：`.twist(angle)`（有限角度、`-3600deg <= angle <= 3600deg`）。
- 動作：現在のメッシュの Z 範囲 `[z_min, z_max]`（長さ `L`）に対し、`z = z_min` で `0deg`、`z = z_max` で `angle` となるよう Z 軸まわりに連続回転する。`angle == 0deg` または `L == 0` は無変換。
- 数式：`theta = angle (rad)`、`w = theta / L`、`phi = w * (z - z_min)`。
  - 位置：`(x', y', z') = (x cos(phi) - y sin(phi), x sin(phi) + y cos(phi), z)`。
  - 法線（逆転置）：`nx' = nx cos(phi) - ny sin(phi)`、`ny' = nx sin(phi) + ny cos(phi)`、`nz' = nz - w * (x * ny - y * nx)` を正規化。

### `.flat`

- 構文：`.flat()`（引数なし）。
- 動作：各三角形について 3 頂点を独立に複製し、その三角形の外向き面法線（Unity 時計回り巻き順 `(p0, p1, p2)` の外積法線）を割り当てる。頂点数は `indices.len()`（`3 × 三角形数`）になるため、実行前に `MAX_VERTICES` 予算を検査する。

### 材質

既定の材質は照明を受ける。引数なしの `.unlit()` は `material()` 宣言とメッシュの両方で使え、色・模様に発光倍率を掛けて描く。`.color()`、`.texture()`、`.emission()`、`.bloom()` と併用できる。

同じ材質に `.metallic()`、`.roughness()`、`.fresnel()`、`.normalMap()` のいずれかを指定すると、値や記述順によらず `.unlit()` と併記できない。メッシュに `.material(名前)` を適用すると、照明の有無を含めて材質が置き換わる。[描画と材質の既定値](rendering-contract.md#メッシュ材質)

## 4. 複製と結合（1 メッシュ化）

すべての複製・結合操作は **1 メッシュ・1 材質・1 つの `.onFrame` 対象** として出力し、`MAX_MESHES`（32）の消費を抑える。UV はコピー元からそのまま引き継ぐ。

### `merge`

- 構文：`let combined = merge(a, b, ...)`（同一ブロック内の生存メッシュ束縛を 2 個以上指定。重複指定・削除済み・別パート参照は診断エラー）。
- 動作：
  - 指定されたメッシュの頂点・インデックスを 1 つのメッシュへ結合し、結合元の束縛は消費（シーンから除去）してメッシュ枠を回収する。
  - 結合元のいずれかが既に `.onFrame` を持つ場合は診断エラーとする（結合後のメッシュに `.onFrame` を付与する）。
  - 初期材質は第 1 引数の材質を引き継ぎ、[材質の指定](#材質)で上書きできる。

### `.radial`

- 構文：`.radial(count, step = 360deg / count, start = 0deg)`
  - `count`：整数 `2..=64`（最終的な総数）。
  - `step`：有限角度（省略時は `360deg / count`）。
  - `start`：有限角度（省略時は `0deg`、元姿勢からの開始角）。
- 動作：`i = 0..count` について、その時点のメッシュをセイバー Z 軸まわりに `start + i * step` 回転したコピーを 1 メッシュへ結合する。

### `.linear`

- 構文：`.linear(count, x = 0mm, y = 0mm, z = 0mm)`
  - `count`：整数 `2..=64`（最終的な総数）。
  - `x` / `y` / `z`：少なくとも 1 軸指定（有限長さ）。
- 動作：`i = 0..count` について、その時点のメッシュを `(i * x, i * y, i * z)` だけ平行移動したコピーを 1 メッシュへ結合する。

### `.mirror`

- 構文：`.mirror(x)` / `.mirror(y)` / `.mirror(z)`（軸識別子 1 つ）。
- 動作：元メッシュと、指定座標面（`X = 0` / `Y = 0` / `Z = 0`）で反転したコピー（該当軸の位置・法線を反転し、各三角形の後ろ 2 頂点を入れ替えて表面巻き順を保持）を 1 メッシュへ結合する。対称面をまたぐ面同士の自動溶接や除去は行わない。

## 5. 頂点予算の検査と可視化

- 上限（片手あたり `MAX_MESHES = 32`、`MAX_VERTICES = 20,000`）は維持する。
- `.radial` / `.linear` / `.mirror` / `.flat` は頂点配列を展開する前に必要頂点数を計算し、上限超過時は内訳付きで診断する（例：`vertex limit exceeded (20000): .radial(8) needs 576 * 8 = 4608 vertices (used 16200)`）。
- `ai get` と `ai bounds` に各メッシュの頂点数（`vertices`）・合計頂点数（`totalVertices`）・上限（`maxVertices`）、および上限 80%（16,000）以上のときの警告フラグ（`vertexBudgetWarning`）を含める。
- 結合メッシュには `sources` が入り、各入力メッシュの完全修飾名（`name`）と最終的な頂点数（`vertices`）を返す。入れ子の結合は元の入力メッシュまで展開する。`.radial`、`.linear`、`.mirror`、`.flat()` の適用後も内訳の合計は結合メッシュの頂点数と一致する。
