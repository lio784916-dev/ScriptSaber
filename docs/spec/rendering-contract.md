# 描画の再現契約

PC Mod（Unity / Direct3D 11）、Windows デスクトップ（Direct3D 11）、Web Studio（WebGL2）の **3 レンダラー間で同じ見た目・色・発光・配置を再現するための契約**。
形状の単一生成ロジック（各プリミティブの頂点生成と UV 展開の詳細）は `crates/geometry`（`mesh.rs`・`extrusion.rs`・`lathe.rs`）を正本とし、言語構文と上限は [言語仕様](language.md) を参照する。

---

## 1. 座標系と調整の適用順序

- **ローカル座標**：XY が断面、`+Z` が刃先方向、単位はメートル（`mm = 1e-3 m`）。頂点は `f32` の位置・外向き法線・無次元 UV、インデックスは 0 始まり `u32`、表面の巻き順は **Unity の時計回り**。
- **左手鏡映**：右手基準で生成した完成形の位置・法線の X 成分を反転し、各三角形の後ろ 2 頂点を入れ替える（UV・材質・名前・フレーム対象は維持）。
- **調整の適用順**：
  1. `adjust` の `param.<名前>` を先に反映して形状・トレイル・フレーム式を評価する。
  2. 共通調整 `thickness` をメッシュ XY、`length` を Z に掛け、法線は各軸の逆倍率を掛けて正規化する（2D 断面編集ハンドルは未調整のローカル mm 座標を使う）。
  3. 自作トレイルは `length` を距離、`thickness` を線幅、`trailLength` を残像時間、`trailOpacity` を不透明度（上限 1）へ適用する。標準トレイルは倍率を ABI で渡し PC ホストが元値へ掛ける。`trailColor` 指定時は静的色とフレーム色更新を上書きする。

---

## 2. 色空間・発光・Bloom

- 固定色・`.onFrame` 更新色は sRGB 8 bit。`context.playerColor` は PC がゲームの配色（曲中の動的変更にも追従）、Studio が左 `(255, 50, 65)`・右 `(45, 127, 255)`。
- `.onFrame` の `mix` は係数を `0..=1` に収め、sRGB バイトを成分ごとに補間して最近接整数へ丸める（中間は大きい方）。
- **sRGB ↔ Linear 変換**（全ホスト共通、`s = byte / 255`、`v = max(linear, 0)`）：
  - sRGB → Linear：`s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055)^2.4`
  - Linear → sRGB：`v <= 0.0031308 ? 12.92 * v : 1.055 * v^(1/2.4) - 0.055`
- **PC Mod の出力**：Linear モードは Linear RGB、Gamma モードはシェーダー側で sRGB 変換して出力（バンドル生成時の設定ではなく **実行中のゲームの色空間** に従う）。RGB に面色、A に `bloom` 重みを書き込み Beat Saber の Bloom へ渡す（不透明被覆と Bloom 重みは独立）。
- **WebGL2 の Bloom 合成**：深度付きオフスクリーン 2 カラーアタッチメントへシーン色（A=1、クリア透明黒）と `rgb * bloom`（Linear）を出力（`RGBA16F` 優先、不可時は `RGBA8` でシーン色のみ sRGB 格納）。2〜4x MSAA 解決後、半解像度（切り上げ）で横・縦の分離ガウスぼかし（中央 `0.227027`、`±1.384615` 各 `0.316216`、`±3.230769` 各 `0.070270`、`CLAMP_TO_EDGE`）を掛け、Linear の面色へ `0.5 × blur` を加算して sRGB へ戻す。
- **Windows（Direct3D 11）**：表面発光は RGB に反映し、Bloom のぼかしパスは省略する。

---

## 3. メッシュ材質シェーダー契約

有効な sRGB 色を線形化し、指定された UV 縞と 3D 色ノイズの倍率を成分ごとに掛けて基礎色 `B` を得る。`.unlit()` は `B * emission`、照明ありは `lit * emission` を出力する。

### 3.1 UV 縞の解析積分

選択軸座標を `c`、`p = c * repeat`、`f = (|dFdx(c)| + |dFdy(c)|) * repeat` とする。`I(t) = 0.5 * floor(t) + max(fract(t) - 0.5, 0)` として、`f < 1024 && |p| < 4194304` のとき `q = fract(p)`・`w = max(f, 0.001)` で `coverage = clamp((I(q + w/2) - I(q - w/2)) / w, 0, 1)`、範囲外は `0.5`。`mix(色1, 色2, coverage)` を RGB に掛ける。

### 3.2 シード付き 3D 格子ノイズ

ローカル位置（左手は鏡映後）を `position / scale` として格子座標を求める。全成分の絶対値が `4194304` 未満なら `cell = floor(...)`・`f = fract(...)`、範囲外は値 `0.5`・勾配 `0`。格子点 `(x, y, z)` の 32 bit 折り返しハッシュ（論理右シフト）：

```text
h = seed ^ (uint(x) * 0x8da6b343) ^ (uint(y) * 0xd8163841) ^ (uint(z) * 0xcb1ab31f)
h ^= h >> 16; h *= 0x85ebca6b; h ^= h >> 13; h *= 0xc2b2ae35; h ^= h >> 16
value = (h >> 8) / 16777215
```

8 隅を軸ごとに `b = f*f*(3 - 2*f)` で X→Y→Z 補間し、解析勾配は各軸の対向面差に `6*f*(1 - f)` を掛ける。色倍率は `mix(min, max, value)`。色と法線で `scale` と `seed` が一致する場合は 1 回のサンプルを共有する。

### 3.3 法線摂動と視点固定照明

正規化ローカル法線 `n` と格子勾配 `g` から接平面射影 `t = g - n * dot(n, g)` を作り、`d = max(scale, height)`、`q = n*(scale/d) - t*(height/d)` として `dot(q, q) > 1e-30 ? normalize(q) : n` を摂動後法線とする。

照明は各カメラ・眼の視点空間（+X 右、+Y 上、+Z カメラ方向、視線固定 `V = (0, 0, 1)`）で、2 つの白色方向光 `normalize((-0.35, 0.65, 0.75))`（強度 `2.0`）と `normalize((0.65, -0.4, 0.15))`（強度 `0.55`）＋ 半球近似（空 `S = 0.62`・地面 `G = 0.32` の線形 RGB）を用いる。直接光は GGX + 相関 Smith + Schlick、環境 BRDF は Karis の `EnvBRDFApprox`：

```text
H = normalize(V + L); NoL = clamp(dot(N, L), 0, 1); NoV = clamp(dot(N, V), 0, 1)
NoH = clamp(dot(N, H), 0, 1); VoH = clamp(dot(V, H), 0, 1)
a = max(roughness^2, 0.0025); a2 = a * a
d = (1 - NoH^2) + a2 * NoH^2; D = a2 / (pi * d * d)
F0 = lerp(vec3(fresnel), B, metallic); F = F0 + (1 - F0) * (1 - VoH)^5
gV = NoL * sqrt(a2 + (1 - a2) * NoV^2); gL = NoV * sqrt(a2 + (1 - a2) * NoL^2)
Vis = 0.5 / max(gV + gL, 1e-6)
direct = ((1 - F) * (1 - metallic) * B / pi + D * Vis * F) * lightIntensity * NoL
hemi(dir) = mix(G, S, 0.5 + 0.5 * dir.y)
R = reflect(-V, N); env = mix(hemi(R), (S + G) / 2, roughness)
r = roughness * (-1, -0.0275, -0.572, 0.022) + (1, 0.0425, 1.04, -0.04)
a004 = min(r.x * r.x, exp2(-9.28 * NoV)) * r.x + r.y
(A, bias) = (-1.04, 1.04) * a004 + r.zw
lit = sum(direct) + (1 - metallic) * B * hemi(N) + env * (F0 * A + bias)
```

### 3.4 PC Mod の環境反射（`NotesReflection`）とホスト間照合

- PC Mod はゲーム資産の Cubemap `NotesReflection` を取得できた場合のみ上式の鏡面 `env` を差し替える（拡散は半球近似のまま）。ワールド視線と摂動後ワールド法線から反射方向を求め、MIP `r * (1.7 - 0.7 * r) * (mipCount - 1)` で 1 回サンプルし、HDR デコード＋線形化して **`1.92` 倍** する（1.40.8 `NotesReflection` の MIP 9 平均輝度 `≈ 0.245` を半球平均 `0.47` に揃える定数倍率で、実行時 GPU 読み戻しを省く）。取得不能時は半球近似へフォールバックする。
- ホスト間照合は PC も半球近似＋Bloom 無効で行い、非飽和面内の平均 sRGB 差 **各チャンネル `2/255` 以内** を目安とする。

### 3.5 Studio のテクスチャ・材質表示

- 縞は UV 正方形、ノイズは `y = 0` の XZ 断面（一辺 `40 × scale` mm）をセル中心サンプルで最大 96×96 セル描画する。法線断面は最大絶対摂動で `[-1, 1] -> RGB` 正規化し、球プレビュー（半径 `20 × scale`）は固定光 `normalize(-0.35, -0.75, 0.65)` で `0.16 + 0.84 * max(dot(n, light), 0)` の陰影を付ける。
- 材質プレビューはホストのシェーダーで半径 50 mm の球を描画する（`.onFrame` とグリッドは不適用）。

---

## 4. トレイル描画と合成契約

- **断面生成（単一コア `crates/geometry/src/trail.rs`）**：刃元を三次 Hermite、刃方向を球面三次 Bézier で補間し、投影誤差 `0.75 px`（投影不可時は `1 mm`）超を最大 8 分割・履歴最大 240 件で生成する。観測間隔 `>= 100 ms` やほぼ正反対の向きで帯を分離する。
- **形状**：`plane` は `bottom`–`top` の四角形帯、`line` は接線×視線方向へ半幅ずつ広げるカメラ正対帯（退化時は世界 +Y、次に +X）。
- **色・Bloom・合成**：年齢 `age`（新 `0`〜旧 `1`）で停止色を sRGB 補間し、Linear 変換後に頂点色補間する。`intensity = (1 - age) * opacity`。固定色の Bloom アルファは `0`、プレイヤー色は `clamp(emission, 0, 1)`。`additive` は `rgb * intensity` をシーンへ、`rgb * intensity * bloomAlpha` を Bloom へ加算。`alpha` は `intensity` で source-over 合成し、Bloom は `bloomAlpha * intensity` を加算する。
- **描画順**：深度テストあり・深度書き込みなし・両面描画。トレイルは AABB 中心からカメラまでの距離が遠い順（同距離は左手→定義順）、帯内部は古いサンプルから順に描く。

---

## 5. プレビュー・カメラ・グリッド規約

- **スイング**：各手を X 軸まわりに `±60°`、片道 `30 / BPM` 秒（1 拍 1 往復、ease-in-out）。停止中は角度・速度 0 でトレイル非表示。
- **グリッド**：YZ 面（`X = 0`）に 10 cm 間隔、`Z = 0` と `Z = 1 m` を強調表示。部位フォーカス・分離表示・材質球では非表示。PC Mod はセイバーとトレイルの後方 10 mm 超に置く。
- **カメラとフィット（Desktop / Web）**：初期視点は `−X` 側から境界中心を見上げ `+Z` が上、垂直画角 `38°`、ニア面下限 `1 mm`。ピッチ 0° 基準距離は `hX + max(hY / a, hZ) / (0.84 * tan(19°))`（最低距離 30 mm）。横ドラッグは表示幅で 1 回転（局所 Z 回転を右合成）。
- **VR 模型配置**：フィット境界の下端中央を基準（ペイン中心へ水平 55 cm・床 1 m、最大縮尺 1/3・切っ先床 150 cm 以下）に置き、拡大縮小・回転（スティック左右・上下、デッドゾーン 0.2）を適用する。
