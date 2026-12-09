# 描画・形状の再現契約

ScriptSaber のメッシュは `scriptsaber-core` が生成する。PC Mod は Unity のメッシュに変換する。Windows と Web は共通のカメラ・形状・材質を ABI で受け取り、Direct3D 11 と WebGL2 で描画する。[プレビュー ABI](unified-runtime-abi.md#アクティブセイバーとプレビュー) · [Studio の描画シーン](studio-architecture.md#描画シーンとレンダラー)

## 座標系と上限

v1 のソース上限は、先頭 BOM を含む UTF-8 の生バイト数で 65,536 バイト。

- セイバーのローカル座標は XY が断面、+Z が刃先方向。位置は m（`mm` は 1/1000 m、`cm` は 1/100 m）。頂点は `f32` の位置・外向き法線・無次元の UV を持つ。インデックスは 0 始まりの `u32` で、3 個ずつ三角形を作る。表面の巻き順は Unity の時計回り。以下の頂点順と外向き法線をそのまま Unity に渡す。[メッシュ生成](../src/mesh.rs) · [Unity 変換](../mod/ScriptSaber/Unity/UnityMeshAdapter.cs)
- `path2` の始点は 1 点、`lineTo` は終点を 1 点追加する。`cubicTo` は de Casteljau 法で `t = i/segments`（`i = 1…segments`）を等間隔に評価する。補間は `f64`、出力は `f32`。既存の始点を含め、閉鎖処理前のサンプルは断面ごとに最大 512 点。[断面の構文](../src/syntax.rs) · [曲線の分割](../src/extrusion.rs)
- `blade` と `grip` の合計で、同時に存在できるメッシュは片手あたり 32 個、頂点は合計 20,000 個。`delete` で消したメッシュの頂点数と個数は枠に戻る。分割数に応じた実際の頂点数を、メッシュの生成前に予算へ加える。[コアの上限](../src/lib.rs) · [メッシュの上限判定](../src/syntax/static_scene.rs) · [頂点数の計算](../src/mesh.rs)

## 形状と UV

以下の形状と UV は右手を基準とする。左手は、変換後のメッシュの位置と法線の X 成分を反転し、各三角形の後ろ 2 頂点を交換する。UV、材質、名前とフレームの対象を引き継ぎ、裏面カリング時の表面の向きを保つ。編集用の 2D 断面は右手基準とする。

基本図形の寸法は正の有限な長さとする。位置引数はシグネチャの順に書き、続けて名前付き引数を任意の順で書ける。寸法には `param` や `let` の長さも使える。Studio の XY 断面は選択中の `path2` の輪郭を表示する。数値リテラルで定義された制御点の軸はドラッグで編集できる。

### 分割数と頂点数

分割数は名前付きの整数定数式で指定する。表の `s` は `segments`、`r` は `rings` または `tubeSegments`、`n` は閉鎖処理後の断面の点数。[造形 DSL の分割数仕様](geometry-dsl.md#既存形状への-segments-追加)

| 形状・操作 | 分割数の範囲（既定値） | 頂点数（既定値） |
| --- | --- | --- |
| 箱 | `segments` 1〜64（1） | `8 + 8(s + 1)`（24） |
| 円柱 | `segments` 3〜64（32） | `4(s + 1)`（132） |
| 円錐 | `segments` 3〜64（32） | `3s + 2`（98） |
| 中空円柱 | `segments` 3〜64（32） | `8s + 4`（260） |
| 球 | `segments` 3〜64（32）、`rings` 3〜32（16） | `(s + 1)(r - 1) + 2s`（559） |
| トーラス | `segments` 3〜64（32）、`tubeSegments` 3〜32（16） | `(s + 1)(r + 1)`（561） |
| `cubicTo` | `segments` 2〜64（24） | 断面に `s` 点を追加 |
| 押し出し | `segments` 1〜64（1） | `2n(s + 2)`（`6n`） |
| 回転体 | `segments` 3〜64（32） | リングごとに `s + 1`、極ごとに `s`、円盤キャップごとに `s + 1` |

### 部品の移動と回転

メソッドチェーンは左から右へ評価する。各操作はその時点のメッシュにセイバーローカル座標で適用する。

- `.scale(factor)` は全軸に同じ倍率を掛ける。`.scale(x = ..., y = ..., z = ...)` は 1〜3 軸に倍率を指定でき、省略した軸は 1。倍率は正の有限無次元数。位置の各成分には倍率を掛け、法線の各成分は倍率で割って正規化する。
- `.move(x = ..., y = ..., z = ...)` は指定軸に符号付きの距離を加算する。`.move(radius = ..., angle = ..., z = ...)` では XY 方向に `(radius cos(angle), radius sin(angle))` を加算する。`radius` と `angle` は一組で指定し、`z` は省略できる。直交座標の `x` または `y` と極座標を混在させると診断エラーになる。移動後も部品の向きと法線を保つ。
- `.rotate(x = ..., y = ..., z = ..., pivot = center)` は少なくとも一つの軸を指定する。回転の既定中心はセイバー原点 `(0, 0, 0)`。`pivot = center` を指定するとその時点のメッシュの AABB 中心 `(min + max) / 2` まわりで回転する。1 回の回転は引数の記述順を問わず固定軸 X → Y → Z（`Rz · Ry · Rx`）で位置と法線に適用する。Z 軸まわりの角度は極座標の移動と同じく、0 度で +X、90 度で +Y。90 度の整数倍には正確な直交成分を使う。

### 部品の変形と面法線

- `.bend(angle, axis = x)` は現在の Z 範囲の下端を固定し、上端までに指定角度だけ X または Y 方向へ円弧状に曲げる。軸の既定値は `x`、角度は ±180° 以内。全頂点で曲率中心を越えないための余裕 `1 - k·u > 1e-4` を要求する。
- `.twist(angle)` は現在の Z 範囲の下端で回転 0、上端で指定角度となるよう Z 軸まわりにねじる。角度は ±3600° 以内。曲げとねじりはそれぞれの位置変換のヤコビ行列の逆転置で法線を変換し、正規化する。角度または Z 範囲の長さが 0 の場合は恒等変換になる。
- `.flat()` は三角形ごとに 3 頂点を確保し、既存の巻き順から求めた外向き面法線を各頂点に割り当てる。元の UV を複製し、頂点展開前に新しい頂点数を片手あたりの予算と照合する。

直交移動の距離はメートルの `f32` に変換してから使う。頂点への各変換は `f64` で実行し、出力は `f32` に丸める。各ステップと `adjust` の適用後に、出力の有限性、法線の向きと三角形の縮退を検査する。位置変換と変形は UV とインデックスを引き継ぐ。Studio の 3D 境界は変換後の頂点から求め、2D 編集には押し出しや回転体の元の輪郭を使う。カスタムトレイルはセイバーのローカル Z 軸に沿い、`plane` の `bottom` と `top` は指定距離で決まる。[変換の計算](../src/mesh.rs) · [形状ステップ](../src/syntax/geometry_steps.rs) · [角度と法線の式](geometry-dsl.md#3-原点基準の変換と変形)

### 箱

`box(W, D, L, segments = 1)` は原点を中心とし、X・Y・Z の範囲はそれぞれ `±W/2`、`±D/2`、`±L/2`。刃を +L/2、柄を −L/2 だけ Z 方向に移すと、Z の範囲はそれぞれ `[0, L]` と `[-L, 0]` になる。[メッシュ生成](../src/mesh.rs)

`x = W/2`、`y = D/2`、`z0 = 最小 Z`、`z1 = 最大 Z` とする。各面で頂点を分け、表に示した順に UV `(0,0)`、`(0,1)`、`(1,1)`、`(1,0)` を割り当てる。面内のインデックスは `(0,1,2)`、`(0,2,3)`。法線は各面の符号付き軸方向。側面のみを Z 方向に等間隔で分割し、UV は元の四隅の間を線形補間する。両端面はそれぞれ 4 頂点の四角形になる。[箱の面と UV](../src/mesh.rs)

| 面の法線 | UV 順の頂点 (X, Y, Z) |
| --- | --- |
| −Z | `(-x,-y,z0)`, `(-x,+y,z0)`, `(+x,+y,z0)`, `(+x,-y,z0)` |
| +Z | `(-x,-y,z1)`, `(+x,-y,z1)`, `(+x,+y,z1)`, `(-x,+y,z1)` |
| −X | `(-x,-y,z0)`, `(-x,-y,z1)`, `(-x,+y,z1)`, `(-x,+y,z0)` |
| +X | `(+x,-y,z0)`, `(+x,+y,z0)`, `(+x,+y,z1)`, `(+x,-y,z1)` |
| −Y | `(-x,-y,z0)`, `(+x,-y,z0)`, `(+x,-y,z1)`, `(-x,-y,z1)` |
| +Y | `(-x,+y,z0)`, `(-x,+y,z1)`, `(+x,+y,z1)`, `(+x,+y,z0)` |

### 円柱

`cylinder(r, L, segments = 32)` は原点中心で、Z は `±L/2`。リングは +X から +Y に向けて等角間隔で `s = segments` 点を取る。`θ = 2πi/s`、断面位置は `r(cos θ, sin θ)`。実装は象限内の `sin` と `cos` を `f64` で求め、入れ替えと符号反転で各象限の値を作り、半径を掛けて `f32` にする。[円柱のメッシュ生成](../src/mesh.rs)

- 両端面の中心 UV は `(0.5, 0.5)`、リングは `(0.5 + cos θ/2, 0.5 + sin θ/2)`。中心を `c`、連続するリング頂点を `i, j` として、−Z 面は `(c,j,i)`、+Z 面は `(c,i,j)` の三角形ファン。法線は各面の ±Z。
- 側面は `U = i/s`、V は −Z 端で 0、+Z 端で 1。+X の継ぎ目に `U = 0` と `U = 1` の頂点を置く。法線は `(cos θ, sin θ, 0)`。一面の頂点を「−Z の i、−Z の j、+Z の j、+Z の i」とし、箱と同じ面内インデックスを使う。

### 円錐

`cone(r, L, segments = 32)` の底面中心は `(0, 0, −L/2)`、先端は `(0, 0, +L/2)`。底面は円柱の −Z 面と同じ `s = segments` 分割、UV、法線、三角形の順序を使う。側面は底面のリングを継ぎ目込みの `s + 1` 頂点で持ち、先端に扇形ごとに 1 頂点を置く。側面三角形の順序は底の `i`、底の `i + 1`、先端。底の UV は `(i/s, 0)`、先端は `((i + 0.5)/s, 1)`。法線は `(L·cos θ, L·sin θ, r)` の単位ベクトルで、先端の θ は各扇形の中間角。底面と側面を合わせて `2s` 三角形。[円錐のメッシュ生成](../src/mesh.rs)

### トーラス

`torus(majorRadius, tubeRadius, axialRadius = tubeRadius, segments = 32, tubeSegments = 16)` は原点中心、主軸は Z。管の中心円の半径を `R = majorRadius`、断面の半径方向と Z 方向の半径をそれぞれ `r = tubeRadius`、`a = axialRadius` とする。`r < R` が必要。

円周を `s = segments`、管断面を `rSeg = tubeSegments` で分割する。`u = i/s`、`v = j/rSeg`、`θ = 2πu`、`φ = 2πv` とし、位置は `((R + r cos φ) cos θ, (R + r cos φ) sin θ, a sin φ)`。外向き法線は `(a cos φ cos θ, a cos φ sin θ, r sin φ)` の単位ベクトル。U は +X から +Y へ一周し、V は断面の外端から +Z 側へ一周する。両方向の継ぎ目を複製し、`2s · rSeg` 三角形を使う。

### 球

`sphere(radius, segments = 32, rings = 16)` は原点中心で、極は Z 軸上に置く。経度を `segments`、緯度を `rings` で分割する。U は +X から +Y へ一周する経度、V は −Z 極で 0、+Z 極で 1 となる緯度。法線は原点から頂点へ向かう単位ベクトル。経度の継ぎ目を複製し、両極には経度区間ごとに U が区間の中点となる頂点を置く。三角形数は `2 · segments · (rings - 1)`。

### 中空円柱

`tube(outerRadius, innerRadius, length, segments = 32)` は原点中心、軸は Z で、端面は `±length/2`。外面・内面・両端の環状面をそれぞれ円周 `segments` 分割で作る。`innerRadius < outerRadius` が必要。

内外の側面とも円柱と同じ U と V を使う。側面の法線は外面では半径方向の外向き、内面では軸向き。端面の法線は各面の ±Z。両端面の UV は `(0.5 + x/(2·outerRadius), 0.5 + y/(2·outerRadius))` で、外周を円柱の端面にそろえる。三角形数は `8 · segments`。

### 押し出し

`close()` は末尾が始点と一致する場合に末尾を除き、隣接点の間にある一直線上の余分な点を除く。面積が 0 でない単純多角形を使い、符号付き面積が負なら始点を残して残りの点順を反転する。端面は耳切り法で三角形化する。最初は先頭から探索し、辺上を含めて他の点を含まない最初の凸角を切り取る。次の探索は削除した位置から続ける。Z = 0 の端面では各三角形の後ろ 2 頂点を交換する。[輪郭の確定と三角形化](../src/extrusion.rs)

- `section.extrude(L, endScale = s, segments = 1)` は元の断面を Z = 0 に置き、XY 原点を基準に一様に `s` 倍した断面を Z = L に置く。`0 < s ≤ 1` で既定値は 1。両端面の UV は元の断面の XY 最小値と最大値で各軸を 0〜1 に正規化した同じ値を使う。法線は Z = 0 で −Z、Z = L で +Z。[押し出しの既定値](../src/syntax/static_scene.rs) · [端面の生成](../src/extrusion.rs)
- 側面の U は元の断面の先頭からの累積辺長を全周長で割った値。先頭点の継ぎ目で U = 0 と U = 1 を使い、側面を Z 方向に `segments` 分割し、各リングの倍率を 1 から `endScale` まで線形補間する。V も 0 から 1 まで線形補間する。隣接する側面間で頂点を分け、側面内では分割の境界の頂点を共有する。根元の辺を `(dx,dy)`、その辺の始点から先端への XY 差を `(tx,ty)` とすると、面の法線は `(dy·L, -dx·L, dx·ty - dy·tx)` を正規化したもの。三次ベジェの区間内部の点では、隣り合う側面の単位法線の和が非ゼロなら正規化して使う。`path2` の始点、直線の終点、三次ベジェの終点では各側面の法線を使う。[側面と法線の生成](../src/extrusion.rs)

### 回転体

`outline.lathe(segments = 32)` は開いた `path2(r, z)` を Z 軸まわりに一周させる。隣接点を結ぶ各区間の外向き法線と巻き順は、輪郭を Z 軸まで閉じた断面の符号付き面積で決める。半径が 0 の端は極へ扇状につなぎ、正の半径の端には円柱と同じ UV と軸方向法線を持つ円盤を張る。

側面の U は +X から +Y へ進む円周方向の割合、V は輪郭の始点からの累積弧長を全弧長で割った値。極の U は各扇形の中点、通常のリングの U は +X の継ぎ目で 0 と 1 に分かれる。直線や曲線の接続点では頂点と法線を区間ごとに分け、曲線区間内部では隣接区間の単位法線を平均して正規化する。Studio で開いた輪郭または `lathe` ステップを選ぶと、横軸 R、縦軸 Z の開いた輪郭と編集ハンドルを表示する。[回転体の生成](../src/lathe.rs) · [回転体の構文と制約](geometry-dsl.md#回転体-lathe)

## 調整の適用順序

`adjust` の `param.<名前>` は、メッシュ・トレイル・フレーム式で参照する `param` の束縛を先に更新する。`thickness` は評価後のメッシュの X・Y に、`length` は Z に掛ける。法線は各軸の倍率の逆数を掛けて正規化する。XY と R–Z の断面と編集ハンドルは共通倍率を適用する前のローカル mm 座標を使う。

自作トレイルは `length` を刃元からの距離、`thickness` を線幅、`trailLength` を残像時間、`trailOpacity` を不透明度に適用する。自作トレイルの不透明度の上限は 1。標準トレイルには長さ・残像時間・不透明度の倍率を ABI で渡し、PC ホストが元の値に掛ける。`trailColor` を指定すると静的色を置き換え、そのトレイルのフレーム色更新を抑える。`showTrail` で表示を切り替える。[構文と値域](pc-mod.md#調整をソースに含める) · [描画 ABI](unified-runtime-abi.md#アクティブセイバーとプレビュー)

## 色、発光、Bloom

固定色と `.onFrame` の更新色は sRGB の RGB 各 8 bit。`context.playerColor` は PC の各手のゲーム設定色で、Studio では左 `(255,50,65)` と右 `(45,127,255)`。既定の材質は `context.playerColor`、`emission = 1`、無照明、Bloom 0。`emission` は 0〜8 の定数で、更新色にも同じ倍率を使う。[材質の既定値](../src/surface.rs) · [発光の値域](../src/syntax.rs) · [Studio の色](../app/src/authoring/session/scene.rs)

`.onFrame` の `mix` は補間係数を 0〜1 に収め、sRGB バイトを成分ごとに補間する。最も近い整数へ丸め、整数の中間なら大きい方を使う。PC と Studio は、手ごとの速度と履歴に曲共通のイベントを組み合わせて左右別に評価し、更新がなければ基本色を使う。PC は同じ Unity フレームの左右で同じ曲内時刻と履歴を参照し、一時停止中は時刻を進めず、曲の開始やシークで履歴を初期化する。Studio はスイングの再生状態にかかわらず、試射時計の現在時刻までの入力列から履歴を再現する。フレーム評価の失敗時は、PC は両手のメッシュとトレイルをゲーム標準へ戻し、Studio は失敗した手のメッシュとトレイルを基本色で表示し続ける。これは v1 の描画差として認める。`.onFrame` のメッシュ更新は材質の有効色だけを置き換える。トレイルの単色更新は固定 sRGB で Bloom アルファ 0、グラデーション更新は停止色にプレイヤー色の印を持てる。[色の補間](../src/frame.rs) · [Studio のフレーム評価](../app/src/authoring/session/scene.rs) · [PC のフレーム更新](../mod/ScriptSaber/Plugin.cs)

コアの `update_trail_geometry` は `plane` と `line` の姿勢履歴を更新し、記録時間に基づいて刃元を三次 Hermite、刃の単位方向を球面三次 Bézier で補間する。各断面の位置は刃元から刃の単位方向へ指定の距離を進めて求める。最新の断面は実測姿勢を使う。鋭い切り返しでは節点の接線を抑え、観測間隔が 100 ms 以上の区間や刃の向きがほぼ正反対になった区間では帯を分ける。

コアは帯の両端（`line` は中心線）を区間の中央と 4 分点で評価し、ホストの行列とビューポートで投影して弦からのずれが 0.75 px を超える区間を二分する。画面に投影できない場合はワールド座標で 1 mm を目安にする。1 区間の分割は最大 8 個で、観測履歴は最大 240 件。表示期限まで補間し、断面ごとに年齢と強度を返す。PC は `Camera.main` の投影情報を C ABI に渡し、容量不足時には必要件数まで作業領域を拡張して同じフレームを再試行する。確保した領域を再利用し、断面の年齢でコアの色をサンプリングして Unity の Mesh に書き込む。Studio は合成姿勢を古い順に同じ Rust API に渡し、相対時刻と原点基準の軸で計算した断面に f64 の平行移動を足す。断面の接続情報から共有頂点と三角形を作り、プレビュー ABI を通じて各ホストへ渡す。[共通の断面生成](../src/trail.rs) · [Windows ABI](unified-runtime-abi.md#トレイル断面と色) · [PC のトレイル描画](../mod/ScriptSaber/SaberTrailVisual.cs)

静的および更新のトレイル グラデーションは、各描画サンプルの年齢 `age`（新しい側 0、古い側 1）で sRGB バイトの停止色を補間する。`newness = 1 - age`、`intensity = newness * opacity` とし、サンプル色は Linear に変換してから頂点色として補間する。Bloom アルファは停止色ごとの色取得元と `emission` から決め、色と同じく補間して `intensity` を掛ける。停止色の位置が等しい場合は後ろの色を優先し、範囲外の `age` は端の色へクランプする。更新の動的な位置は評価時に 0〜1 に収め、前の位置より小さければ前の位置にそろえる。サンプル間は頂点補間のため、厳密なピクセル単位の sRGB 補間ではない。[トレイル色のサンプル](../src/lib.rs) · [Studio のトレイル](../app/src/authoring/session/scene.rs) · [PC のトレイル描画](../mod/ScriptSaber/SaberTrailVisual.cs)

各ホストのメッシュ材質の線形化は RGB 各成分に次の式を適用する。`s` は sRGB バイトを 255 で割った値。`v` は Linear RGB の成分で、sRGB へ戻す前に `max(v, 0)` にする。キャンバス合成の出力 RGB は 0〜1 に収める。[WebGL2 の色変換と合成](../hosts/web/src/shaders.js)

| 変換 | しきい値以下 | しきい値を超える場合 |
| --- | --- | --- |
| sRGB → Linear (`s ≤ 0.04045`) | `s / 12.92` | `((s + 0.055) / 1.055)^2.4` |
| Linear → sRGB (`v ≤ 0.0031308`) | `12.92 * v` | `1.055 * v^(1/2.4) - 0.055` |

PC は Linear RGB の基本色・更新色・縞色をシェーダーのベクトルで渡す。Linear モードは描画先に Linear RGB を出し、Unity が最終画面へ変換する。Gamma モードではシェーダーの出力 RGB を sRGB 化する。出力変換の選択には、シェーダーバンドルを生成した Unity プロジェクトの設定ではなく、実行中のゲームの色空間を使う。PC はメッシュの RGB と `bloom` の重みを framebuffer の RGB と A に書き込み、Beat Saber の Bloom に渡す。メッシュの被覆率は不透明で、Bloom の重みと独立する。[PC の材質](../mod/ScriptSaber/SaberShaders.cs) · [Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader)

### WebGL2 の Bloom 合成

深度付きオフスクリーン描画の 2 つのカラーアタッチメントに、シーン色（面のアルファは 1、クリア値は透明の黒）と `rgb * bloom`（Linear RGB）を出す。`EXT_color_buffer_float` が利用でき、ターゲットを確保できれば `RGBA16F`、それ以外は `RGBA8`。`RGBA8` ではシーン色だけを sRGB で格納し、合成時に Linear に戻す。色と深度の両方が対応する 2〜4 サンプルの構成があればマルチサンプルで描画し、両アタッチメントを解決する。[ターゲットの確保](../hosts/web/src/renderer.js) · [シーンの出力](../hosts/web/src/shaders.js)

Bloom 寄与があるとき、各辺を半分に切り上げた解像度で、横、縦の順に分離ガウスぼかしを行う。線形フィルターで中央を重み `0.227027`、両側の `±1.384615` を各 `0.316216`、`±3.230769` を各 `0.070270` でサンプルする。オフセットの単位はぼかしターゲットの画素で、テクスチャの端は `CLAMP_TO_EDGE`。合成ではシーンの RGB をアルファが正ならアルファで割って面色を求める。ぼかした RGB の 0.5 倍を Linear の面色に足してから sRGB に戻す。背景の RGB は sRGB に変換したにじみの色で、面の被覆がない画素ではシーン側の加算色も含める。アルファは背景 RGB の最大成分。MSAA の境界では解決後のシーンアルファで面と背景を補間する。[ターゲットのフィルター設定](../hosts/web/src/renderer.js) · [ぼかしと合成](../hosts/web/src/shaders.js)

## メッシュ材質

各ホストは有効な sRGB 色を線形化し、UV 縞と 3D 色ノイズのうち指定された色倍率を成分ごとに掛けて `B` を求める。照明の有無は `metallic`、`roughness`、`fresnel`、`normalMap` の明示指定からコアで決まる。`bloom` の既定値は 0 で、色の取得元や照明の有無にかかわらず同じ値を適用する。[材質の型と既定値](../src/surface.rs) · [WebGL2 シェーダー](../hosts/web/src/shaders.js)

### UV 縞の積分

`repeat` は選んだ UV 軸 1 単位あたりの色の組の数（整数 1〜256）。選んだ軸の座標を `c` とし、`p = c * repeat`、`f = fwidth(c) * repeat` とする。`fwidth(c) = abs(dFdx(c)) + abs(dFdy(c))`。第 1 色は周期の前半、第 2 色は後半。第 2 色の被覆率 `coverage` を画素の位相幅で平均し、`mix(色1, 色2, coverage)` を RGB に掛ける。[表面の構文](../src/syntax/surface.rs) · [Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../hosts/web/src/shaders.js)

```text
I(t) = 0.5 * floor(t) + max(fract(t) - 0.5, 0)
f < 1024 かつ abs(p) < 4194304 のとき
    q = fract(p)
    w = max(f, 0.001)
    coverage = clamp((I(q + w/2) - I(q - w/2)) / w, 0, 1)
それ以外は coverage = 0.5
```

### シード付き 3D 格子ノイズ

`position / scale` を格子座標とする。`position` は `.move(...)` と左手の鏡映を反映したセイバーのローカル位置、`scale` は正の格子間隔 (m)。PC と Web はともに鏡映後の位置で色と法線のノイズを評価するため、ノイズ自体は左右の鏡像とは限らない。各成分の絶対値が `4194304` 未満なら `floor` で格子セル、`fract` でセル内位置 `f` を得る。範囲外は値 0.5、勾配 0。`seed` は `u32` で、PC では下位・上位 16 bit を渡してシェーダーで再結合する。[ノイズの設定](../src/surface.rs) · [PC のシード設定](../mod/ScriptSaber/SaberShaders.cs) · [Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../hosts/web/src/shaders.js)

格子点 `(x,y,z)` のハッシュは符号付き座標を 32 bit のビット列として扱い、乗算を `2^32` で折り返す。`>>` は論理右シフト。

```text
h = seed ^ (uint(x) * 0x8da6b343) ^ (uint(y) * 0xd8163841) ^ (uint(z) * 0xcb1ab31f)
h ^= h >> 16
h *= 0x85ebca6b
h ^= h >> 13
h *= 0xc2b2ae35
h ^= h >> 16
格子点の値 = (h >> 8) / 16777215
```

セルの 8 隅を、軸ごとに `b = f*f*(3 - 2*f)` を使って X、Y、Z の順に線形補間する。格子座標での解析勾配は、各軸の対向面の補間値の差に、その軸の `6*f*(1 - f)` を掛ける。色倍率は `mix(min, max, ノイズ値)`。`.range(min, max)` の条件は `0 ≤ min ≤ max ≤ 1` で、指定を省略した色ノイズは `[0, 1]` を使う。色と法線の間隔・シードが同じ場合は値と勾配を同じサンプルから使う。[ノイズ範囲の構文](../src/syntax/surface.rs) · [Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../hosts/web/src/shaders.js)

### 法線摂動と視点固定照明

ローカル法線を正規化した `n`、ノイズの格子勾配を `g` とし、接平面への射影 `t = g - n * dot(n,g)` を作る。摂動の高さ `height` と格子間隔 `scale` は m。`d = max(scale, height)`、`q = n*(scale/d) - t*(height/d)` とし、`dot(q,q) > 1e-30` なら `normalize(q)`、それ以外は `n` を使う。[Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../hosts/web/src/shaders.js)

照明の視点空間は +X が右、+Y が上、+Z がカメラ方向。PC は `UnityObjectToWorldNormal` と `UNITY_MATRIX_V` の 3×3 部分を順に適用する。Windows と Web のカメラは同じ注視点・視点・上方向と透視投影を使う。Web では注視点から視点への単位方向を `B`、指定された上方向を `U₀` として、`R = normalize(cross(U₀, B))`、`U = cross(B, R)` を作る。ローカル法線を `R`、`U`、`B` に射影し、結果を正規化する。[Unity の法線変換](../mod/ScriptSaber/Shaders/Surface.shader) · [Windows の描画](../hosts/desktop/renderer.cpp) · [Web の視点行列](../hosts/web/src/renderer.js)

照明は、二つの白色方向光 `normalize((-0.35, 0.65, 0.75))` と `normalize((0.65, -0.4, 0.15))` を各カメラ・眼の視点空間に置く。Linear 強度は順に 2.0 と 0.55。非金属成分の環境項は `0.12 * (1 - metallic) * B`。反射モデルは GGX、相関 Smith、Schlick を使う。視線方向 `V = (0, 0, 1)` を固定し、ステージ照明と光源までの距離は入力に含めない。

各光を `L`、正規化した視点法線を `N` とする。`NoL` と `NoV` が正で `length(V + L) ≥ 1e-6` の光を加算する。`NoL`、`NoV`、`NoH`、`VoH` は下式の内積を 0〜1 に収めた値。色の演算は成分ごとに行う。

```text
H = normalize(V + L)
NoL = clamp(dot(N, L), 0, 1)
NoV = clamp(dot(N, V), 0, 1)
NoH = clamp(dot(N, H), 0, 1)
VoH = clamp(dot(V, H), 0, 1)
a = max(roughness * roughness, 0.0025)
a2 = a * a
d = (1 - NoH * NoH) + a2 * NoH * NoH
D = a2 / (pi * d * d)
F0 = lerp(vec3(fresnel), B, metallic)
F = F0 + (1 - F0) * (1 - VoH)^5
gV = NoL * sqrt(a2 + (1 - a2) * NoV * NoV)
gL = NoV * sqrt(a2 + (1 - a2) * NoL * NoL)
Vis = 0.5 / max(gV + gL, 1e-6)
direct = ((1 - F) * (1 - metallic) * B / pi + D * Vis * F) * lightIntensity * NoL
lit = sum(direct) + 0.12 * (1 - metallic) * B
rgb = (lightingEnabled ? lit : B) * emission
```

PC と Web の画面色は Bloom を無効にし、露出を固定した非飽和面の内側で比較する。平均 sRGB の許容差は各チャンネル 2/255 を目安とする。Unity と Web は Bloom の合成処理が異なるため、Bloom は発生の有無と強度の傾向を比較する。[Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../hosts/web/src/shaders.js)

### Studio のテクスチャ表示

Studio はセルの中心をサンプルする。UV 縞の積分幅は軸方向の 1 セル分で、色リテラルを線形 RGB に変換してから混ぜる。色ノイズは線形の乗数で白を変調する。法線の断面は摂動後のローカル法線 `n` と摂動前法線の差を全セル・全成分の最大絶対値で割り、`[-1, 1]` から RGB に写す。差が全セルでゼロなら中間色で表示する。断面のポインターの RGB は `n * 0.5 + 0.5` で求める。球の法線には同じ摂動式を使い、固定方向 `normalize(-0.35, -0.75, 0.65)` からの拡散光 `0.16 + 0.84 * max(dot(n, light), 0)` で陰影を付ける。縞、色ノイズ、球の線形 RGB は sRGB 化し、法線断面は RGB の表示値をそのまま UI 頂点色のバイトにする。[Studio のサンプリング](../app/src/studio/texture.rs)

## レンダラーの対応範囲

| 項目 | PC Mod | Windows（Direct3D 11） | Web（WebGL2） |
| --- | --- | --- | --- |
| 形状・材質 | Unity のメッシュと `ScriptSaber/Surface` を使う | 共通頂点・材質から UV 縞、3D ノイズ、法線摂動、照明と発光を描く | Windows と同じ材質規則を GLSL で評価する |
| 配置・視点 | ゲームの刃元に置き、標準セイバーの軸へ +Z を合わせる | 共通のプレビューカメラで透視投影する | 同じプレビューカメラで透視投影する |
| Bloom | Beat Saber のポストエフェクトへアルファを渡す | 表面の発光を RGB に反映する。Bloom のぼかしは省く | 半解像度でぼかし、Linear RGB へ加算する |
| トレイル | `stock` はゲーム標準。自作トレイルは姿勢履歴から毎フレーム生成する | Viewer と Studio の評価済みトレイル形状を共通の `scriptsaber_preview_trail_v1` ABI から取得して描く | Windows と同じ `scriptsaber_preview_trail_v1` ABI の評価済みトレイル形状を描き、シーンと Bloom を別々に合成する |

Web ではトレイルを両面描画し、メッシュに対して深度テストする。深度への書き込みは行わない。`additive` は `rgb * intensity` をシーンへ、`rgb * intensity * bloomAlpha` を Bloom へ加算する。`alpha` は前者を `intensity` で source-over 合成し、後者を Bloom へ加算する。`RGBA8` 経路はシーン側で sRGB に変換した RGB を使う。[WebGL2 の材質とトレイル](../hosts/web/src/shaders.js) · [WebGL2 の描画パス](../hosts/web/src/renderer.js)

PC の `plane` は各サンプルの刃元・刃先を結ぶ `bottom`・`top` の Z 位置を頂点にし、隣接サンプル間を四角形にする。`line` は追跡点を結び、各断面の 2 頂点をどちらも中心に置いて、接線方向を接線ベクトル、符号付きの半幅をその `w` に載せる。`ScriptSaber/Trail` の頂点シェーダーが `normalize(cross(接線, _WorldSpaceCameraPos - 中心)) * w` だけ頂点をずらすため、帯は描画するカメラと眼ごとに正面を向き、ワールド空間で一定幅のまま遠いほど細く見える。外積が退化するときは世界の上方向、次に +X を使う。メッシュの境界は幅だけ広げる。トレイル材質の `_Color` の RGB に `emission` 倍率を適用する（`ApplyEmission`）。単色の `additive` では `_Color.a` に Bloom 用アルファを設定する。Linear モードでは Unity の色プロパティを経由して描画時の RGB を線形化する。`additive` の頂点色には `opacity` と古い側から 0 への時間フェードだけを `(intensity, intensity, intensity, intensity)` として書き込み、`Blend One One` で加算する。`alpha` の Color パスでは `_Color.a = 1` を設定し、固定色や `.onFrame` の単色更新でも頂点色のアルファ `coverage = newness * opacity` を使って RGB を `One OneMinusSrcAlpha` で上に重ねる。Bloom 用のアルファは別の UV 成分に載せ、`ColorMask A` のパスで `bloom_alpha * coverage` を加算する。固定色は Bloom 用アルファ 0、プレイヤー色は `clamp(emission, 0, 1)` とする。履歴は 1 トレイルあたり 240 サンプルまで。[PC のトレイル描画](../mod/ScriptSaber/SaberTrailVisual.cs) · [PC の材質と発光](../mod/ScriptSaber/SaberVisual.cs)

PC のプレイ中は、トレイルのメッシュ AABB の中心からカメラまでの距離が遠い順に描く。距離が等しいときは左手、次に `trail` 内の定義順とし、Unity の `sortingOrder` に明示する。1 本の帯は古いサンプルから新しいサンプルへ描く。重ね合わせの結果は視点と距離に依存する。[PC の並べ替え](../mod/ScriptSaber/Plugin.cs)

### ビューワーと Studio のプレビュー

ビューワーと Studio は同じスイングで各手を X 軸まわりに ±60° 振る。ビューワーは選択作品を両手に適用する。片道は `30 / BPM` 秒で、1 拍で 1 往復する。120 BPM・刃長 1 m なら 0.125 秒で中央を約 13.16 m/s で通過し、0.25 秒で反対側に達し、0.5 秒で元の端に戻る。トレイルは同じ ease-in-out の位相を使い、最大 1/120 秒間隔で最大 240 サンプルを取り、短い寿命でも少なくとも 2 姿勢を使う。スイングの停止中は振り角を 0°、速度を 0 m/s とし、スイングのトレイルは描かない。Studio の試射効果はホストの実時間で進む。ビューワーはゲームプレイと独立した空のイベント履歴を使う。投影サイズは指定せず、コアのワールド誤差を使う。`stock` の上端は刃先の Z（Studio では表示メッシュの Z の最大値、得られなければ 1 m）とし、刃の全長の `plane` として扱う。[Studio のスイング](../app/src/authoring/session/scene.rs)

背景は 3D・XY 断面・テクスチャ・材質で共通の暗い灰色とする。Desktop と Web のセイバー 3D 表示では、X = 0 の YZ 面に 10 cm 間隔のグリッドを置き、根元の Z = 0 と刃方向の Z = 1 m を太く明るい線とラベルで示す。グリッドは両手の Y 位置を覆い、スイングや長軸回転に追従しない。アプリが共通カメラで投影した線を UI メッシュとして描画矩形内に描き、ホストはその上にセイバーとトレイルを合成する。

固定視点は −X 側から中心を見て、+Z を画面の上にする。垂直画角は 38°。自動フィットでは、各セイバーの Z 範囲を軸上の線分とし、頂点の最大半径 `max(hypot(x, y))` を加えた境界を使う。線分の両端を ±60° 振ったときの各軸の極値に半径を加減する。Studio では各手の姿勢と位置を反映した境界を合わせる。再生中の表示対象トレイルも、平面の両端またはラインの Z と半線幅から境界に含める。さらに X = 0 で両手の Y 位置を覆うグリッド幅と Z = 0〜1 m を含めるため、短い刃でも 1 m の目安が収まり、長い刃も全体が収まる。

境界の中心を照準とし、深さ・幅・高さの半寸法を `hX, hY, hZ`、描画矩形の縦横比を `a = 幅 / 高さ` とする。視点距離は `hX + max(hY / a, hZ) / (0.84 × tan(38° / 2))`。最も近い奥行きでも投影が各辺から描画矩形の 8% 以上内側に収まる。フィットは描画矩形、形状、展示構成、表示対象トレイルの境界で決まり、スイング位相と長軸回転からは独立する。[自動フィット](../app/src/scene.rs)

3D 表示の横ドラッグは表示幅を 1 回転とする。姿勢とスイングの右側に局所 Z 軸回転を合成するため、トレイルの中心軸は保たれる。プレビューのトレイルは、帯の AABB 中心が視点から奥にある順で ABI から渡す。同じ奥行きでは左手、次に定義順とする。

PC Mod の専用画面と Solo 選曲タブでは、セイバーと曲面 UI の間にワールド空間の YZ グリッドを置く。10 cm 間隔と両手を覆う Y 範囲は共通ランタイムで決め、Z = 0 と Z = 1 m は太く明るい線で示す。グリッドと展示、グリッドと曲面 UI の隙間はそれぞれ 10 mm を超える。表示対象トレイルの境界は停止中もフィットに含めるため、グリッドの位置と縮尺はスイングの開始・停止、位相、長軸回転を通じて固定される。グリッドはセイバーの 3D 展示があるときだけ表示し、材質の球も対象外とする。Left と Right にも曲面 UI を描画し、標準レーザーは各円筒面の座標へ変換する。

実機確認と Studio の操作手順は各ガイドに、各製品・ツールの開発状況は開発ロードマップに記載する。[PC Mod](pc-mod.md) · [Web](../hosts/web/README.md) · [Windows](../hosts/desktop/README.md) · [開発ロードマップ](development-roadmap.md)
