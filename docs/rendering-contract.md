# 描画・形状の再現契約

ScriptSaber のメッシュは `scriptsaber-core` が生成する。PC Mod は Unity のメッシュに変換し、Studio の WebGL2 と CLI は Engine が返すシーンを使う。[Windows DLL と C# の接続](windows-interop.md#名前付きメッシュ) · [Studio の描画シーン](studio-architecture.md#描画シーンとレンダラー) · [シーン JSON](studio-cli.md#シーン-json-と-png-の座標色)

## 座標系と上限

- セイバーのローカル座標は XY が断面、+Z が刃先方向。位置は m（`mm` は 1/1000 m、`cm` は 1/100 m）。頂点は `f32` の位置・外向き法線・無次元の UV を持つ。インデックスは 0 始まりの `u32` で、3 個ずつ三角形を作る。表面の巻き順は Unity の時計回り。以下の頂点順と外向き法線をそのまま Unity に渡す。[メッシュ生成](../src/mesh.rs) · [Unity 変換](../mod/ScriptSaber/Unity/UnityMeshAdapter.cs)
- `path2` の始点は 1 点、`lineTo` は終点を 1 点追加する。`cubicTo` は de Casteljau 法で `t = i/24`（`i = 1…24`）を等間隔に評価する。補間は `f64`、出力は `f32`。既存の始点を含め、閉鎖処理前のサンプルは断面ごとに最大 512 点。[断面の構文](../src/syntax.rs) · [曲線の分割](../src/extrusion.rs)
- `blade` と `grip` の合計で、同時に存在できるメッシュは片手あたり 32 個、頂点は合計 20,000 個。`delete` で消したメッシュの頂点数と個数は枠に戻る。箱は 24 頂点、円柱は 132 頂点、押し出しは閉鎖処理後の点数を `n` として `6n` 頂点を使う。[コアの上限](../src/lib.rs) · [メッシュの上限判定](../src/syntax/static_scene.rs) · [頂点数の計算](../src/mesh.rs)

## 形状と UV

### 箱

`box(W, D, L)` は原点を中心とし、X・Y・Z の範囲はそれぞれ `±W/2`、`±D/2`、`±L/2`。刃を +L/2、柄を −L/2 だけ Z 方向に移すと、Z の範囲はそれぞれ `[0, L]` と `[-L, 0]` になる。`box(...)`、`cylinder(...)`、`extrude(...)` の `.move(...)` は全頂点に累積移動量を加える。省略軸の移動量は 0 で、法線と UV は形状生成時の値を使う。[メッシュ生成](../src/mesh.rs) · [移動の処理](../src/syntax/static_scene.rs)

`x = W/2`、`y = D/2`、`z0 = 最小 Z`、`z1 = 最大 Z` とする。各面で頂点を分け、表に示した順に UV `(0,0)`、`(0,1)`、`(1,1)`、`(1,0)` を割り当てる。面内のインデックスは `(0,1,2)`、`(0,2,3)`。法線は各面の符号付き軸方向。[箱の面と UV](../src/mesh.rs)

| 面の法線 | UV 順の頂点 (X, Y, Z) |
| --- | --- |
| −Z | `(-x,-y,z0)`, `(-x,+y,z0)`, `(+x,+y,z0)`, `(+x,-y,z0)` |
| +Z | `(-x,-y,z1)`, `(+x,-y,z1)`, `(+x,+y,z1)`, `(-x,+y,z1)` |
| −X | `(-x,-y,z0)`, `(-x,-y,z1)`, `(-x,+y,z1)`, `(-x,+y,z0)` |
| +X | `(+x,-y,z0)`, `(+x,+y,z0)`, `(+x,+y,z1)`, `(+x,-y,z1)` |
| −Y | `(-x,-y,z0)`, `(+x,-y,z0)`, `(+x,-y,z1)`, `(-x,-y,z1)` |
| +Y | `(-x,+y,z0)`, `(-x,+y,z1)`, `(+x,+y,z1)`, `(+x,+y,z0)` |

### 円柱

`cylinder(r, L)` は原点中心で、Z は `±L/2`。リングは +X から +Y に向けて等角間隔で 32 点を取る。`θ = 2πi/32`、断面位置は `r(cos θ, sin θ)`。実装は象限内の `sin` と `cos` を `f64` で求め、入れ替えと符号反転で各象限の値を作り、半径を掛けて `f32` にする。[円柱のメッシュ生成](../src/mesh.rs)

- 両端面の中心 UV は `(0.5, 0.5)`、リングは `(0.5 + cos θ/2, 0.5 + sin θ/2)`。中心を `c`、連続するリング頂点を `i, j` として、−Z 面は `(c,j,i)`、+Z 面は `(c,i,j)` の三角形ファン。法線は各面の ±Z。
- 側面は `U = i/32`、V は −Z 端で 0、+Z 端で 1。+X の継ぎ目に `U = 0` と `U = 1` の頂点を置く。法線は `(cos θ, sin θ, 0)`。一面の頂点を「−Z の i、−Z の j、+Z の j、+Z の i」とし、箱と同じ面内インデックスを使う。

### 押し出し

`close()` は末尾が始点と一致する場合に末尾を除き、隣接点の間にある一直線上の余分な点を除く。面積が 0 でない単純多角形を使い、符号付き面積が負なら始点を残して残りの点順を反転する。端面は耳切り法で三角形化する。最初は先頭から探索し、辺上を含めて他の点を含まない最初の凸角を切り取る。次の探索は削除した位置から続ける。Z = 0 の端面では各三角形の後ろ 2 頂点を交換する。[輪郭の確定と三角形化](../src/extrusion.rs)

- `section.extrude(L, endScale = s)` は元の断面を Z = 0 に置き、XY 原点を基準に一様に `s` 倍した断面を Z = L に置く。`0 < s ≤ 1` で既定値は 1。両端面の UV は元の断面の XY 最小値と最大値で各軸を 0〜1 に正規化した同じ値を使う。法線は Z = 0 で −Z、Z = L で +Z。[押し出しの既定値](../src/syntax/static_scene.rs) · [端面の生成](../src/extrusion.rs)
- 側面の U は元の断面の先頭からの累積辺長を全周長で割った値。先頭点の継ぎ目で U = 0 と U = 1 を使い、V は Z = 0 で 0、Z = L で 1。各面に 4 頂点を置き、面内の頂点・インデックス順は円柱と同じ。根元の辺を `(dx,dy)`、その辺の始点から先端への XY 差を `(tx,ty)` とすると、面の法線は `(dy·L, -dx·L, dx·ty - dy·tx)` を正規化したもの。三次ベジェの区間内部の点では、隣り合う側面の単位法線の和が非ゼロなら正規化して使う。`path2` の始点、直線の終点、三次ベジェの終点では各側面の法線を使う。[側面と法線の生成](../src/extrusion.rs)

## 色、発光、Bloom

固定色と `on frame` の更新色は sRGB の RGB 各 8 bit。`context.playerColor` は PC の各手のゲーム設定色で、Studio では左 `(255,50,65)` と右 `(45,127,255)`。既定の材質は `playerColor` と `emission = 1` で、表面効果は空。`emission` は 0〜8 の定数で、更新色にも同じ倍率を使う。[材質の既定値](../src/lib.rs) · [発光の値域](../src/syntax.rs) · [Studio Engine の色](../tools/Studio/engine/src/session/scene.rs)

`on frame` の `mix` は補間係数を 0〜1 に収め、sRGB バイトを成分ごとに補間する。最も近い整数へ丸め、整数の中間なら大きい方を使う。Studio は左右の速度で個別に評価し、更新がなければ基本色を使う。片手の評価に失敗した場合も、その手のメッシュとトレイルは基本色を使う。PC は各手のゲームの刃の速度で更新し、評価で例外が発生した場合はメッシュとトレイルを含めてゲーム標準モデルへ戻る。`on frame` の単色更新は固定 sRGB だけを扱い、Bloom アルファは 0 になる。グラデーション更新の停止色にはプレイヤー色の印を持て、描画側が手ごとの色と Bloom アルファに解決する。[色の補間](../src/frame.rs) · [Studio Engine のフレーム評価](../tools/Studio/engine/src/session/scene.rs) · [PC のフレーム更新](../mod/ScriptSaber/Plugin.cs)

PC の `plane` と `line` は、記録時間に基づいて刃元を三次 Hermite、刃の単位方向を球面三次 Bézier で補間する。各断面の位置は刃元から刃の単位方向へ指定の距離を進めて求める。最新の断面は実測姿勢を使う。鋭い切り返しでは節点の接線を抑え、観測間隔が 100 ms 以上の区間や刃の向きがほぼ正反対になった区間では帯を分ける。

PC は帯の両端（`line` は中心線）を区間の中央と 4 分点で評価し、`Camera.main` に投影して弦からのずれが 0.75 px を超える区間を二分する。画面に投影できない場合はワールド座標で 1 mm を目安にする。1 区間の分割は最大 8 個で、観測履歴は最大 240 件。履歴の表示範囲まで補間し、時間から色とフェードを評価する。 [PC の軌道補間](../mod/ScriptSaber/TrailCurve.cs) · [PC のトレイル描画](../mod/ScriptSaber/SaberTrailVisual.cs)

静的および更新のトレイル グラデーションは、各描画サンプルの年齢 `age`（新しい側 0、古い側 1）で sRGB バイトの停止色を補間する。`newness = 1 - age`、`intensity = newness * opacity` とし、サンプル色は Linear に変換してから頂点色として補間する。Bloom アルファは停止色ごとの色取得元と `emission` から決め、色と同じく補間して `intensity` を掛ける。停止色の位置が等しい場合は後ろの色を優先し、範囲外の `age` は端の色へクランプする。更新の動的な位置は評価時に 0〜1 に収め、前の位置より小さければ前の位置にそろえる。サンプル間は頂点補間のため、厳密なピクセル単位の sRGB 補間ではない。[トレイル色のサンプル](../src/lib.rs) · [Studio Engine のトレイル](../tools/Studio/engine/src/session/scene.rs) · [PC のトレイル描画](../mod/ScriptSaber/SaberTrailVisual.cs)

WebGL2 の色変換は RGB 各成分に次の式を適用する。`s` は sRGB バイトを 255 で割った値。`v` は Linear RGB の成分で、sRGB へ戻す前に `max(v, 0)` にする。キャンバス合成の出力 RGB は 0〜1 に収める。[WebGL2 の色変換](../tools/Studio/web/src/surface-shader.ts) · [合成](../tools/Studio/web/src/bloom.ts)

| 変換 | しきい値以下 | しきい値を超える場合 |
| --- | --- | --- |
| sRGB → Linear (`s ≤ 0.04045`) | `s / 12.92` | `((s + 0.055) / 1.055)^2.4` |
| Linear → sRGB (`v ≤ 0.0031308`) | `12.92 * v` | `1.055 * v^(1/2.4) - 0.055` |

- PC の Linear モードでは `emission ≠ 1` のとき `(color.linear * emission).gamma` を色プロパティに格納し、Unity がアップロード時に Linear に変換する。Gamma モードでは RGB にそのまま倍率を掛ける。表面効果はこの RGB から始める。縞と MatCap の色プロパティも Unity の色変換を使う。[PC の発光設定](../mod/ScriptSaber/SaberVisual.cs) · [PC の表面設定](../mod/ScriptSaber/SaberShaders.cs)
- Web の表面効果は `Linear(有効色) * emission` から始める。表面設定が空の部品は、正規化した視点法線と `normalize((-0.35,0.65,0.75))`、`normalize((0.65,-0.4,0.15))` の内積をそれぞれ下限 0 にした `key` と `fill` を使う。`clamp(sRGB * (0.40 + 0.61*key + 0.22*fill) + 0.05*key^6, 0, 1)` を Linear に戻してから `emission` を掛ける。[WebGL2 シェーダー](../tools/Studio/web/src/surface-shader.ts)
- 更新色がなく基本色の取得元が `playerColor` のとき、`bloomAlpha = clamp(emission, 0, 1)`。固定色 `fixedSrgb` と `on frame` の更新色では `bloomAlpha = 0`。PC は作成時に基本色の取得元を使い、フレーム更新を適用した部品には固定された更新色とアルファ 0 を書く。PC のアルファはゲームの Bloom 入力で、部品の面は不透明に描く。Web では `baseColorSource` と `frameColorSrgb` から毎回判定し、`frameColorSrgb` が `null` に戻れば基本色の規則に戻る。[PC の材質と更新処理](../mod/ScriptSaber/SaberVisual.cs) · [Web の Bloom 判定](../tools/Studio/web/src/surface-shader.ts) · [Web の各メッシュの描画](../tools/Studio/web/src/preview.ts)

### WebGL2 の Bloom 合成

深度付きオフスクリーン描画の 2 つのカラーアタッチメントに、シーン色（面のアルファは 1、クリア値は透明の黒）と `shadeRgb * bloomAlpha`（Linear RGB）を出す。`EXT_color_buffer_float` が利用でき、ターゲットを確保できれば `RGBA16F`、それ以外は `RGBA8`。`RGBA8` ではシーン色だけを sRGB で格納し、合成時に Linear に戻す。アンチエイリアス有効時は色と深度の両方が対応する 4 以下のサンプル数があればマルチサンプルで描画し、両アタッチメントを解決する。[ターゲットの確保](../tools/Studio/web/src/bloom-targets.ts) · [シーンの出力](../tools/Studio/web/src/surface-shader.ts)

Bloom 寄与があるとき、各辺を半分に切り上げた解像度で、横、縦の順に分離ガウスぼかしを行う。線形フィルターで中央を重み `0.227027`、両側の `±1.384615` を各 `0.316216`、`±3.230769` を各 `0.070270` でサンプルする。オフセットの単位はぼかしターゲットの画素で、テクスチャの端は `CLAMP_TO_EDGE`。合成ではシーンの RGB をアルファが正ならアルファで割って面色を求める。ぼかした RGB の 0.5 倍を Linear の面色に足してから sRGB に戻す。背景の RGB は sRGB に変換したにじみの色で、アルファはその最大成分。MSAA の境界では解決後のシーンアルファで面と背景を補間する。[ターゲットのフィルター設定](../tools/Studio/web/src/bloom-targets.ts) · [ぼかしと合成](../tools/Studio/web/src/bloom.ts)

## 表面シェーダー

PC の `ScriptSaber/Surface` と WebGL2 の表面パスは、テクスチャの色倍率を成分ごとに RGB に掛け、その後 MatCap の照明色を掛ける。テクスチャには UV 縞か色ノイズを指定できる。法線ノイズは MatCap が有効なときに使う。[表面材質の型と既定値](../src/surface.rs) · [Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../tools/Studio/web/src/surface-shader.ts)

### UV 縞の積分

`repeat` は選んだ UV 軸 1 単位あたりの色の組の数（整数 1〜256）。選んだ軸の座標を `c` とし、`p = c * repeat`、`f = fwidth(c) * repeat` とする。`fwidth(c) = abs(dFdx(c)) + abs(dFdy(c))`。第 1 色は周期の前半、第 2 色は後半。第 2 色の被覆率 `coverage` を画素の位相幅で平均し、`mix(色1, 色2, coverage)` を RGB に掛ける。[表面の構文](../src/syntax/surface.rs) · [Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../tools/Studio/web/src/surface-shader.ts)

```text
I(t) = 0.5 * floor(t) + max(fract(t) - 0.5, 0)
f < 1024 かつ abs(p) < 4194304 のとき
    q = fract(p)
    w = max(f, 0.001)
    coverage = clamp((I(q + w/2) - I(q - w/2)) / w, 0, 1)
それ以外は coverage = 0.5
```

### シード付き 3D 格子ノイズ

`position / scale` を格子座標とする。`position` は `.move(...)` を反映したセイバーのローカル位置、`scale` は正の格子間隔 (m)。各成分の絶対値が `4194304` 未満なら `floor` で格子セル、`fract` でセル内位置 `f` を得る。範囲外は値 0.5、勾配 0。`seed` は `u32` で、PC では下位・上位 16 bit を渡してシェーダーで再結合する。[ノイズの設定](../src/surface.rs) · [PC のシード設定](../mod/ScriptSaber/SaberShaders.cs) · [Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../tools/Studio/web/src/surface-shader.ts)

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

セルの 8 隅を、軸ごとに `b = f*f*(3 - 2*f)` を使って X、Y、Z の順に線形補間する。格子座標での解析勾配は、各軸の対向面の補間値の差に、その軸の `6*f*(1 - f)` を掛ける。色倍率は `mix(min, max, ノイズ値)`。`.range(min, max)` の条件は `0 ≤ min ≤ max ≤ 1` で、指定を省略した色ノイズは `[0, 1]` を使う。色と法線の間隔・シードが同じ場合は値と勾配を同じサンプルから使う。[ノイズ範囲の構文](../src/syntax/surface.rs) · [Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../tools/Studio/web/src/surface-shader.ts)

### 法線摂動と二灯 MatCap

ローカル法線を正規化した `n`、ノイズの格子勾配を `g` とし、接平面への射影 `t = g - n * dot(n,g)` を作る。摂動の高さ `height` と格子間隔 `scale` は m。`d = max(scale, height)`、`q = n*(scale/d) - t*(height/d)` とし、`dot(q,q) > 1e-30` なら `normalize(q)`、それ以外は `n` を使う。[Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../tools/Studio/web/src/surface-shader.ts)

MatCap の視点空間は +X が右、+Y が上、+Z がカメラ方向。PC は `UnityObjectToWorldNormal`、`UNITY_MATRIX_V` の 3×3 部分の順に適用し、結果を正規化する。Web ではローカル Z スピンを先に、手の姿勢の X、Y、Z の回転をその順に適用する。方位角を `a`、仰角を `p` とし、`R = (sin(a),-cos(a),0)`、`U = (0,0,1)`、`D = (cos(a),sin(a),0)` を作る。回転後の法線を、行が `R`、`cos(p)*U - sin(p)*D`、`-sin(p)*U - cos(p)*D` の行列で視点空間に移し、正規化する。最後の行は投影用の奥行き軸と逆向き。移動は法線の行列に入らない。[Unity の法線変換](../mod/ScriptSaber/Shaders/Surface.shader) · [Web の視点行列](../tools/Studio/web/src/preview-state.ts)

MatCap のベース色は既定で白。最大 2 灯を記述順に加算する。各灯の `angle`（0〜360°）は画面右から上へ測り、`tilt`（0〜90°）はカメラ方向からの傾き。`width` は 0° より大きく 90° 以下で、`cos(width)` が `f32` で 1 に丸まる幅はエラー。`intensity` は 0〜8。三角関数に渡す角度はラジアンに直す。[MatCap の構文](../src/syntax/surface.rs) · [灯方向の計算](../src/surface.rs)

```text
L = (sin(tilt)*cos(angle), sin(tilt)*sin(angle), cos(tilt))
r2 = max(2*(1 - cos(width)), 1e-7)
w = clamp(1 - dot(N - L, N - L)/r2, 0, 1)
attenuation = w*w*(3 - 2*w)
lighting = MatCap のベース色 + Σ(灯色 * intensity * attenuation)
RGB = RGB * lighting
```

`N` は正規化した視点法線。GPU は `L` と `cos(width)` をコアで評価済みの値として受け取る。Web と PC の Linear モードではベース色と灯色に Linear RGB を使う。[Unity シェーダー](../mod/ScriptSaber/Shaders/Surface.shader) · [WebGL2 シェーダー](../tools/Studio/web/src/surface-shader.ts)

## レンダラーの対応範囲

| 項目 | PC Mod | Studio WebGL2 | Studio CLI の CPU PNG |
| --- | --- | --- | --- |
| コアのメッシュ | 位置・法線・UV・インデックスを Unity へ渡す | 位置・法線・UV・インデックスで描画 | 位置とインデックスで描画。照明には投影後の三角形の面法線を使う |
| 面の描画 | `ScriptSaber/Surface` と `Hidden/Internal-Colored` は裏面カリングと深度書き込みを有効にする | 両面を深度テスト付きで描画 | 両面を走査し、サンプルごとに最も手前の色を選ぶ |
| 配置・視点 | ゲームの刃元に置き、標準セイバーの軸へ +Z を合わせる | 独自の正投影とドラッグ角・ズーム。左右の姿勢は Engine から取得 | Engine のカメラによる正投影と左右の姿勢。別パネルの固定 XY 断面も描画 |
| 基本色・フレーム色 | ゲームの色と速度 | Studio Engine の固定プレイヤー色と左右の設定速度 | Web と同じ Engine の有効色。sRGB バイトに面ごとの明暗を掛ける |
| 表面効果・発光 | UV 縞、3D ノイズ、法線摂動、MatCap、`emission` | UV 縞、3D ノイズ、法線摂動、MatCap、`emission` | 簡易の面照明のみ |
| 表面設定が空のとき | 既定のプレイヤー色・倍率 1・フレーム色更新対象外なら `Unlit/Color`（使えなければ `Sprites/Default`）。その他は `Hidden/Internal-Colored` | 視点法線に応じた基本照明 | 同じ簡易の面照明 |
| Bloom | Beat Saber のポストエフェクトへアルファを渡す | 専用の半解像度ぼかしと加算合成 | なし |
| トレイル | `stock` はゲーム標準、`plane`/`line` は履歴から独自メッシュを毎フレーム生成する。どちらの `blend` も `ScriptSaber/Trail` で描く。`blend = additive` は 1 つ目のパスで RGBA を `Blend One One` で加算し、Bloom パスは書き込まない。`blend = alpha` は 2 パス（RGB を `One OneMinusSrcAlpha`、Bloom アルファを `One One`）で描く。`line` の幅は頂点シェーダーが描画するカメラ・眼ごとに付ける。`_Color` の RGB に `emission` を適用し、頂点色に `opacity` と時間フェードを持つ。単色では `additive` が Bloom アルファを `_Color.a` に、`alpha` が UV に持つ。`alpha` の `_Color.a` は 1 とする。gradient はサンプルごとの色を頂点 RGB に載せ、`emission` は `_Color` 側に残す。`on frame` の単色更新は固定色として `_Color` の RGB に適用し、Bloom アルファを 0 にする。裏面描画・Unlit。毎フレーム `sortingOrder` を遠い順に設定する | スイング表示中だけ、表示中の手の履歴を両面・深度テストあり・深度書き込みなしで描く。`plane` と `stock` は隣接サンプルを四角形でつなぎ、`line` は接線と視線方向の外積で幅を付ける。`additive` は `srgbToLinear(colorsSrgb) * emission * intensity` をシーンと Bloom に加算する。`alpha` は同じ色をシーン色の RGB に、`coverage = intensity` をアルファに書き、Bloom には `bloomAlpha` を掛けて加算する。RGBA8 のフォールバックでは sRGB 空間で合成する。Engine の `order` 順に描く | スイング表示中だけ、表示中の手について Engine が作った帯をメッシュの後に描く。`plane` と `stock` は隣接サンプルを四角形でつなぎ、`line` は接線と視線方向の外積で幅を付ける。両面を描き、メッシュの深度より手前の部分だけ合成し、深度は書き込まない。`additive` は Linear RGB を加算し、`alpha` は `coverage` で source-over 合成する。Engine の `order` 順に描く。`stock` は刃の全長の `plane` で近似する。Bloom なし |

CPU PNG の面照明は、投影後の三角形の外積を正規化し、その Z が正になる向きを `N` とする。sRGB の各バイトに `0.50 + 0.50 * max(0, dot(N, (-0.32,-0.45,0.82)))` を掛けて整数に丸め、画素あたり 2×2 のサンプルの RGB を平均する。[PC の配置と材質](../mod/ScriptSaber/SaberVisual.cs) · [WebGL2 のメッシュ描画](../tools/Studio/web/src/preview.ts) · [CPU の投影とラスタライズ](../tools/Studio/src/render.rs)

PC の `plane` は各サンプルの刃元・刃先を結ぶ `bottom`・`top` の Z 位置を頂点にし、隣接サンプル間を四角形にする。`line` は追跡点を結び、各断面の 2 頂点をどちらも中心に置いて、接線方向を接線ベクトル、符号付きの半幅をその `w` に載せる。`ScriptSaber/Trail` の頂点シェーダーが `normalize(cross(接線, _WorldSpaceCameraPos - 中心)) * w` だけ頂点をずらすため、帯は描画するカメラと眼ごとに正面を向き、ワールド空間で一定幅のまま遠いほど細く見える。外積が退化するときは世界の上方向、次に +X を使う。メッシュの境界は幅だけ広げる。材質の `_Color` の RGB には、メッシュ材質と同じ規則で `emission` 倍率を適用する（`ApplyEmission`）。単色の `additive` では `_Color.a` に Bloom 用アルファを設定する。`_Color` プロパティ経由で Unity が Linear 色空間の sRGB→Linear 変換を行うため、メッシュ材質と同じ発光の見え方になる。`additive` の頂点色には `opacity` と古い側から 0 への時間フェードだけを `(intensity, intensity, intensity, intensity)` として書き込み、`Blend One One` で加算する。`alpha` の Color パスでは `_Color.a = 1` を設定し、固定色や `on frame` の単色更新でも頂点色のアルファ `coverage = newness * opacity` を使って RGB を `One OneMinusSrcAlpha` で上に重ねる。Bloom 用のアルファは別の UV 成分に載せ、`ColorMask A` のパスで `bloom_alpha * coverage` を加算する。固定色は Bloom 用アルファ 0、プレイヤー色は `clamp(emission, 0, 1)` とする。履歴は 1 トレイルあたり 240 サンプルまで。[PC のトレイル描画](../mod/ScriptSaber/SaberTrailVisual.cs) · [PC の材質と発光](../mod/ScriptSaber/SaberVisual.cs)

トレイルの描画順は、現在のメッシュ AABB の中心とカメラ位置の距離が遠い順とする。距離が等しいときは左手、次に `trail` 内の定義順とし、`additive` と `alpha` が混在しても同じ順序を使う。1 本のトレイルは古いサンプルから新しいサンプルへ描く。PC は毎フレーム `sortingOrder` を明示し、Unity の自動ソートに任せない。Studio Engine が同じ規則で `order` を決め、Web と CLI はその順に描く。したがって、重なったトレイルの見た目は記述順だけでなく視点と距離にも依存する。[PC の並べ替え](../mod/ScriptSaber/Plugin.cs) · [Engine の並べ替え](../tools/Studio/engine/src/session/scene.rs)

Studio のスイングは 1 拍ごとに左右の手を X 軸まわりに ±60° 往復させ、ease-in-out の角度でサンプル間隔 1/120 秒・最大 240 サンプルを取る。`stock` の上端はメッシュの Z の最大値（なければ 1 m）とし、刃の全長の `plane` として扱う。[Studio のスイング](../tools/Studio/engine/src/session/scene.rs)

実機確認と Studio の操作手順は各ガイドに、各製品・ツールの開発状況は開発ロードマップに記載する。[PC Mod](pc-mod.md) · [Studio Web](studio-web.md) · [Studio CLI](studio-cli.md) · [開発ロードマップ](development-roadmap.md)
