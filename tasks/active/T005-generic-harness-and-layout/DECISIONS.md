# DECISIONS <ID>

SPEC の範囲内で、実装が自分で決めたこと。追記のみ。

## D1（S1）表面の期待値を S1 で組み立てる
- 判断：SPEC 設計 3 の表面プロパティの期待値を `SurfaceExpectation`（`SurfaceObservation.cs`）として S1 で実装し、`observed.expectedParts[].surface` を最初から埋める。
- 理由：`expectedParts[].surface` は設計 5 の結果 JSON の一部であり、S4 で JSON の形を変えると同じ利用側を 2 回直すことになる。期待値は `MeshSurface` だけから決まる純粋な計算で、S4 の照合もこれを使える。
- 影響範囲：`SurfaceObservation.cs`（追加のみ）、`SaberExpectation.cs`。S4 では観測値との照合とゲートだけを足す。

<!-- 書式
## D1（S2）<短い題>
- 判断：
- 理由：
- 影響範囲：<ファイル・挙動>
-->
