export type AiReplyFormat = "source" | "commands";

export interface AiPromptOptions {
  aiContext: string;
  request: string;
  replyFormat: AiReplyFormat;
  currentRevision: number;
  documentName: string;
}

const REQUEST_PLACEHOLDER = "[ここにやりたい変更や相談内容を記入してください / Describe your request here]";

const CURRENT_DSL_GUIDE = [
  "## Current ScriptSaber DSL Rules",
  "- Use only `let`, `blade {}`, `grip {}`, `trail {}`, and `on frame {}` at the top level, with no version header. Do NOT invent unsupported syntax such as `meta {}`, `param`, `context.swingSpeed`, or user-defined functions.",
  "- Units: lengths `mm`, `cm`, `m`; angles `deg`; speed `m / 1s` (e.g. `8m / 1s`).",
  "- 2D & 3D geometry inside `blade { ... }` / `grip { ... }`:",
  "  - `let section = path2(x, y).cubicTo(control1 = (x, y), control2 = (x, y), end = (x, y)).lineTo(x, y).close()`",
  "  - `section.extrude(700mm, endScale = 0.15)` extrudes from Z=0 toward +Z.",
  "  - `box(x, y, z)`, `cylinder(radius, length)` (centered at local origin, Z along blade)",
  "  - `.move(x = ..., y = ..., z = ...)`, `.material(mat)`, `.color(#RRGGBB | context.playerColor | name)`, `.emission(0..8)`, `delete <name>`",
  "- Surfaces & materials:",
  "  - `material().color(...).emission(...).matcap(cap).texture(tex).normalMap(noise.toNormal(height = ...))`",
  "  - `texture.stripes(along = u|v, repeat = 1..256, colors = (#RRGGBB, #RRGGBB))`",
  "  - `texture.noise(scale = ..., seed = <uint>)` with `.range(min, max)` and `.toNormal(height = ...)`",
  "  - `matcap().color(#RRGGBB).light(angle = ...deg, tilt = ...deg, intensity = 0..8, color = #RRGGBB, width = ...deg)` (max 2 lights)",
  "- Dynamic blocks:",
  "  - `trail {}` (standard Beat Saber trail)",
  "  - For a named mesh `blade.body` and existing colors `bodyRest` and `bodyFast`:",
  "",
  "        on frame {",
  "            let t = (saber.speed / (8m / 1s)).clamp(0, 1)",
  "            blade.body.color(mix(bodyRest, bodyFast, t))",
  "        }",
].join("\n");

export function buildAiPrompt(options: AiPromptOptions): string {
  const request = options.request.trim() || REQUEST_PLACEHOLDER;
  const formatInstructions = options.replyFormat === "source"
    ? [
        "## Required Reply Format (Updated .scriptsaber)",
        "- Return **exactly one** fenced Markdown code block labeled `scriptsaber` containing the **complete** updated `.scriptsaber` file so I can paste your reply directly into ScriptSaber Studio.",
        "- Do **not** omit unchanged parts with `...` or placeholder comments, and do **not** include any other `scriptsaber` code block.",
        "- Preserve existing comments and unrelated sections unless my request asks to change them.",
        "- Keep any brief explanation outside the code block.",
      ]
    : [
        "## Required Reply Format (Studio Logical Commands)",
        `- Return **only** ScriptSaber Studio logical commands (one command per line, plain text or inside a single fenced code block). Current base revision is \`${options.currentRevision}\`.`,
        "- Supported commands:",
        `  - \`replace-text ${options.currentRevision} [{"start":<utf8_byte_start>,"end":<utf8_byte_end>,"text":"..."}]\` (group independent edits in one array and use offsets in the original UTF-8 bytes, including BOM and line endings)`,
        `  - \`paste-source ${options.currentRevision} "<json_escaped_full_source>"\``,
        "  - `step <stop_number>`",
        "  - `frame on` / `frame off`",
        "  - `speed left <m/s>` / `speed right <m/s>`",
        "  - `pose left|right set <true|false> <x_m> <y_m> <z_m> <rx_deg> <ry_deg> <rz_deg>`",
        "- Do **not** include explanations inside the command block or invent undocumented commands.",
      ];

  return [
    `You are assisting with editing the ScriptSaber file \`${options.documentName}\` in ScriptSaber Studio.`,
    "",
    "## Request",
    request,
    "",
    ...formatInstructions,
    "",
    CURRENT_DSL_GUIDE,
    "",
    "---",
    "",
    options.aiContext.trimEnd(),
    "",
  ].join("\n");
}

/**
 * Extracts raw logical command lines from an AI reply.
 * If the text contains a single fenced Markdown code block, returns its body;
 * otherwise returns the raw lines directly.
 */
export function extractPastedCommands(input: string): string {
  const normalized = input.replace(/^\ufeff/, "").replace(/\r\n?/g, "\n");
  const lines = normalized.split("\n");
  const blocks: string[] = [];
  let openFenceLen = 0;
  let current: string[] = [];

  for (const line of lines) {
    const trimmed = line.trimStart();
    const indent = line.length - trimmed.length;
    if (indent <= 3 && trimmed.startsWith("```")) {
      let len = 0;
      while (len < trimmed.length && trimmed[len] === "`") len++;
      const rest = trimmed.slice(len).trim();
      if (openFenceLen === 0) {
        if (!rest.includes("`")) {
          openFenceLen = len;
          current = [];
          continue;
        }
      } else if (len >= openFenceLen && rest.length === 0) {
        blocks.push(current.join("\n"));
        openFenceLen = 0;
        current = [];
        continue;
      }
    }
    if (openFenceLen > 0) {
      current.push(line);
    }
  }

  if (openFenceLen !== 0) throw new Error("The pasted command block is missing a closing fence.");
  if (blocks.length > 1) throw new Error("Paste a single command block. The reply contains multiple command blocks.");
  const commands = (blocks[0] ?? normalized).trimEnd();
  if (!commands) throw new Error("Paste at least one logical command.");
  return commands;
}

export function isSessionTomlFile(name: string): boolean {
  return name.toLowerCase().endsWith(".toml");
}

export function defaultExportFilename(
  documentName: string,
  extension: ".md" | ".toml",
): string {
  const stem = documentName.replace(/\.scriptsaber$/i, "").trim() || "scriptsaber-studio";
  const suffix = extension === ".md" ? "-ai-prompt.md" : "-session.toml";
  return `${stem}${suffix}`;
}
