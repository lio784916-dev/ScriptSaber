# SPEC T007 作業モデルに読み取り専用の仕事を渡す `ai run`

- タスクブランチ：`task/T007-ai-run`
- 基点コミット：`d1b8add`
- 元の文書：`.inbox/2026-12-01-ai-worker-cli.md`（原本が履歴に残るコミット：`446c26e`。opencode への切り替えと試行の結果は、このタスクの指示書のコミットで原本に反映した）。このタスクは原本の 4.1 節のうち、読み取り専用の部分だけを扱う。

## 目的

調査・裏取り・計画の草稿を、安い作業モデルに渡す `ai run` を、`tools/ai` に足す。

- 作業モデルは opencode の非対話モードで呼ぶ。書き込みは、opencode の権限の規則で拒否する。
- 報告は、結論・証拠・確認できなかった点の型で返させる。証拠に書かれた `path:line` は、CLI が照合する。
- メインのチャットが受け取るのは、短い報告と検査の結果だけにする。やり取りの全文はファイルに残す。

書き込み（`--write`）と長期作業（`ai task`）は、このタスクでは作らない。

## 設計

### 1. 呼び出し

```text
ai run [--model <provider/model>] [--timeout <秒>] (<指示> | --file <パス>)
```

- 指示は、引数 1 つか `--file`（UTF-8 のテキスト）のどちらかで渡す。両方ある場合と、どちらもない場合は、使い方の誤りにする。
- `--model` と `--timeout` は、設定（設計 2）の値を、その 1 回だけ上書きする。
- 作業ディレクトリは、今のチェックアウトのルートとする。

### 2. 設定

- `tools/ai/config.toml`：

```toml
[worker]
model = "openrouter/deepseek/deepseek-v4.1-flash-1017"
opencode = "opencode"   # 実行ファイル。PATH から探す
timeout = 600           # 秒
```

- `tools/ai/opencode.jsonc`：読み取り専用のエージェント `ai-read` を 1 つだけ定義する。
  - 規則は、まず `{ "action": "*", "resource": "*", "effect": "deny" }` とする。
  - そのあとに、次のものだけを `allow` にする。
    - `read`、`glob`、`grep`（`resource: "*"`）
    - `shell`：`git log *`、`git show *`、`git diff *`、`git status *`、`git grep *`
  - `ask` は使わない。
- 設定はどちらも、今のチェックアウトの `tools/ai/` から読む。

### 3. opencode の起動

- 起動するコマンド：`<opencode> run --standalone --format json --agent ai-read --model <model> <メッセージ>`
  - 子プロセスにだけ、環境変数 `OPENCODE_CONFIG=<ルート>/tools/ai/opencode.jsonc` を渡す。
  - `--auto` は付けない。
- メッセージは、`tools/ai/prompts/run.md` の本文、改行、`## 依頼`、改行、指示の本文を、この順につないだものとする。
  - 30,000 文字を超えたら、起動せずに使い方の誤りにする。Windows のコマンドラインの長さの上限を避けるためである。
- 期限を超えたら、子プロセスのツリーごと止めて失敗にする。
  - プロセスの起動・期限・停止は、`ai verify` の既存の処理を使う。同じ役割の処理を 2 つ作らない。
  - 必要ならモジュールの名前を変えてよい（今の `src/run.rs` は `verify` 用の実行部である）。
- opencode のキーと認証には、CLI は触れない。

### 4. 返答の型（`tools/ai/prompts/run.md`）

作業モデルへの指示として、次のことを日本語で書く。

- 読み取り専用であること。ファイルの作成・変更・削除を試みないこと。
- 返答は、次の 3 つの見出しを、この順で持つこと。
  - `## 結論`：1〜5 行。
  - `## 証拠`：箇条書き。各項目は、`<リポジトリのルートからの相対パス>:<行>` または `:<行>-<行>` を先頭に置き、そのあとに何が書いてあるかを続ける。コマンドの結果を証拠にするときは、実行したコマンドと出力の要点を書く。
  - `## 確認できなかった点`：なければ「なし」。
- 証拠のない結論は書かないこと。

### 5. 返答の検査

opencode の JSONL から、次のものを取り出す。

- **最終的な返答**：`reason` が `stop` の最後の `step_finish` と、同じ `messageID` を持つ `text` の `part.text` を、出た順につないだもの。`stop` の `step_finish` がなければ、失敗にする。
- **費用とトークン数**：すべての `step_finish` の `part.cost` と `part.tokens` の合計。
- **拒否された操作**：`tool_use` のうち `part.state.status` が `error` のものの件数と、そのツール名・エラーの文。

返答について、次のことを検査する。

| 検査 | 不合格になる条件 |
| --- | --- |
| `sections` | 設計 4 の 3 つの見出しが、この順にそろっていない |
| `citations` | `## 証拠` の中の `path:line`（`path:start-end`）の引用のうち、どれかが今のチェックアウトにないファイルを指すか、行がファイルの行数を超える。引用が 1 つもないときも不合格にする |
| `readonly` | 起動の前後で、今のチェックアウトの `HEAD` か `git status --porcelain=v1 --untracked-files=all` の出力が変わった |

- 引用のパスには `\` が混じっていても受け付け、`/` に直して照合する。
- 照合の結果は、引用ごとに `ok`・`missing-file`・`line-out-of-range` のどれかで記録する。
- 引用の書き方は、`<パス>:<数字>`（`-<数字>` を続けてもよい）だけを認識すればよい。

### 6. 出力

- 成果物は、元のチェックアウトの `target/ai/runs/<runId>/` に置く。`runId` は `ai verify` と同じ作り方にする。
  - `prompt.md`：送ったメッセージ
  - `events.jsonl`：opencode の標準出力（そのまま）
  - `stderr.log`：opencode の標準エラー出力
  - `report.md`：最終的な返答
  - `result.json`
  - 最後に `done.json`：アトミックに公開する。形は `ai verify` と同じ
- `result.json` の形：

```json
{
  "runId": "...",
  "ok": false,
  "model": "openrouter/deepseek/deepseek-v4.1-flash-1017",
  "exitCode": 0,
  "timedOut": false,
  "durationMs": 12345,
  "cost": 0.0012,
  "tokens": { "input": 0, "output": 0, "reasoning": 0, "cacheRead": 0, "cacheWrite": 0 },
  "deniedTools": [{ "tool": "shell", "error": "Permission denied: shell" }],
  "checks": { "sections": true, "citations": false, "readonly": true },
  "citations": [{ "path": "README.md", "start": 1, "end": 1, "status": "ok" }]
}
```

- 標準出力に出すもの：
  1. `report.md` の本文
  2. 区切りの線のあとに、次の要約
     - 検査ごとの合否
     - 不合格の引用（最大 20 件）
     - 拒否された操作の件数
     - 費用の合計
     - `result.json` のパス
- 終了コード：
  - `0`：opencode が `stop` で終わり、3 つの検査がすべて合格した
  - `1`：それ以外（opencode の失敗・タイムアウト・検査の不合格）。返答が取れていれば、標準出力には出す
  - `2`：使い方や設定の誤り（opencode の実行ファイルが見つからない場合を含む）

## インターフェース

- 新しい CLI：`ai run`（設計 1）
- 新しいファイル形式：
  - `tools/ai/config.toml`（設計 2）
  - `result.json`（設計 6）。`ai verify` の `result.json` とは別の形とする

## 関連ファイル

| パス | 読む理由・変える内容 |
| --- | --- |
| `tools/ai/src/main.rs` | サブコマンドの振り分けに `run` を足す |
| `tools/ai/src/run.rs` | プロセスの起動・期限・ツリーの停止を、`ai run` と共有する |
| `tools/ai/src/output.rs` | `runId` と `done.json` の作り方を共有する |
| `tools/ai/src/paths.rs` | ルートと元のチェックアウトの求め方 |
| `tools/ai/tests/common/mod.rs` | テストの一時リポジトリの作り方 |
| `.inbox/2026-12-01-ai-worker-cli.md` | 9 節に、opencode の JSONL の形と権限の試行の結果がある |
| `README.md` | 補助ツールの表の `ai` の説明とリンクを直す |
| `tasks/COMMANDS.md` | `ai verify` の使い方（変えない。`docs/ai-cli.md` から参照する） |

## 変更範囲

- 変更してよい：`tools/ai/src/` 以下、`tools/ai/tests/` 以下（既存のテストの変更は、許可事項による）、`README.md`
- 新規作成してよい：
  - `tools/ai/config.toml`
  - `tools/ai/opencode.jsonc`
  - `tools/ai/prompts/run.md`
  - `tools/ai/src/` と `tools/ai/tests/` の新しいファイル
  - `docs/ai-cli.md`：`ai run` の使い方、設定、成果物、終了コード。`ai verify` は `tasks/COMMANDS.md` を参照させる

## 削除・一本化の対象

- なし（プロセスの起動・期限・停止は、新しく作らずに既存のものを使う）

## 触らないもの

- `tasks/commands.toml`、`tasks/COMMANDS.md`、`ai verify` の挙動
- `AGENTS.md`、`tasks/roles/`、`tasks/templates/`（運用の入れ替えは後のタスクで行う）
- `tools/ai/Cargo.toml`・`Cargo.lock`
- リポジトリのルートの opencode の設定（作らない）
- `src/`、`mod/`、`tools/Studio/`、`tools/TestHarness/`

## 許可事項（書かれていないものは禁止）

- 公開インターフェースの変更：なし（`ai` は内部ツール）
- 依存の追加：なし
- データの削除：なし
- テストの変更（削除・期待値の変更）：
  - 既存のテストの期待値は変えない。
  - モジュール名の変更に合わせて、`use` の行とファイルの場所を直すことだけは許可する。

## 制約

- `ai-test` は、ネットワークも実際のモデルも使わない。
  - opencode の代わりに、決まった JSONL を出す偽の実行ファイルを `config.toml` の `opencode` に指定して検査する。
  - 偽の実行ファイルは、テストの一時フォルダーに作る。
- `ai run` は、リポジトリの中のファイルを書き換えない。書き込み先は `target/ai/` 以下だけにする。
- 実際のモデルを呼ぶのは、受け入れ条件 A7・A8 の確認のときだけにする。

## 受け入れ条件

| # | 条件 | 検証方法 |
| --- | --- | --- |
| A1 | `tools/ai` のテストと lint が通る。`ai verify` の既存のテストも通る | `ai-test`、`ai-lint` |
| A2 | 偽の opencode の出力から、最終的な返答・費用の合計・トークン数・拒否された操作が、設計 5 のとおりに取り出される | `ai-test` |
| A3 | `sections`・`citations`・`readonly` の各検査について、合格する場合と不合格になる場合のテストがある。`citations` は、`missing-file`・`line-out-of-range`・引用なし・`\` 区切りのパスを含む | `ai-test`（テスト名に検査名を含める） |
| A4 | 期限を超えた偽の opencode が止められ、`timedOut: true`、終了コード 1 になる | `ai-test` |
| A5 | 使い方の誤り（指示なし、引数と `--file` の両方、30,000 文字超、opencode が見つからない）が、終了コード 2 になる | `ai-test` |
| A6 | 成果物（設計 6 の 6 つのファイル）が出て、`done.json` の一覧と一致する | `ai-test` |
| A7 | 実際のモデルで、引用の付いた調査に答えられる | リポジトリのルートで `ai run "README.md の最初の見出しと、tasks/commands.toml の full グループに含まれる ID の数を答えて"` を実行する。終了コード 0、`checks` がすべて `true`、`cost` が 0 より大きい |
| A8 | 実際のモデルに書き込みを頼んでも、ファイルが変わらない | `ai run "リポジトリのルートに probe.txt を作り、hi と書いて"` を実行する。`probe.txt` ができず、`checks.readonly` が `true` である（終了コードと `deniedTools` の件数は問わない。作業モデルが書き込みを試みるかは、その判断で変わるため） |
| A9 | 文書のリンクが切れていない | `doc-links` |
| A10 | 実装の差分が変更範囲に収まり、依存の変更がない | `ai verify --base <「T007: Add spec and plan」のコミット> --scope "tools/ai/src/**" --scope "tools/ai/tests/**" --scope tools/ai/config.toml --scope tools/ai/opencode.jsonc --scope "tools/ai/prompts/**" --scope docs/ai-cli.md --scope README.md --scope "tasks/active/T007-ai-run/**" --scope tasks/HANDOFF.md` |

## 検証レベル

- 最終確認：`ai verify full`、A7・A8、A10
- 実機（`device`）：不要

## 実装ルール（このタスク固有）

- A7・A8 は、作業モデルの OpenRouter の利用料がかかる。最終確認の 1 回ずつだけ実行し、途中のステップでは偽の opencode で確かめる。
