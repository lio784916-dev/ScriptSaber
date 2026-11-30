import { DSL_REFERENCE, VERIFIED_EXAMPLES } from "./dsl-reference.ts";
import type { StudioDiagnostic } from "./editor";
import { normalizeEditorText } from "./editor-text.ts";
import type { SaberPose } from "./protocol";

export type AiReplyFormat = "source" | "commands";

export interface AiPromptSnapshot {
  documentName: string;
  source: string;
  currentRevision: number;
  diagnostics: readonly StudioDiagnostic[];
  commandContext: {
    cursor: { line: number; column: number };
    stop: number;
    displayedRevision: number;
    view: { frameEnabled: boolean; left: SaberPose; right: SaberPose };
  };
}

export interface AiPromptOptions {
  snapshot: AiPromptSnapshot;
  request: string;
  replyFormat: AiReplyFormat;
}

const REQUEST_PLACEHOLDER = "[ここにやりたい変更や相談内容を記入してください / Describe your request here]";
const REPAIR_REQUEST = "Fix all diagnostics below and preserve the intended shape and materials.";

export function buildAiPrompt({ snapshot, request, replyFormat }: AiPromptOptions): string {
  const { documentName, currentRevision, source, diagnostics, commandContext } = snapshot;
  const repairReply = replyFormat === "source"
    ? "Return the complete valid .scriptsaber file."
    : "Return only the Studio logical commands that repair the source.";
  const requestText = request.trim() || (diagnostics.length > 0 ? `${REPAIR_REQUEST} ${repairReply}` : REQUEST_PLACEHOLDER);
  const formatInstructions = replyFormat === "source"
    ? [
        "## Required Reply Format (Updated .scriptsaber)",
        "",
        "- Return **exactly one** fenced Markdown code block labeled `scriptsaber` containing the **complete** updated `.scriptsaber` file so I can paste your reply directly into ScriptSaber Studio.",
        "- Do **not** omit unchanged parts with `...` or placeholder comments, and do **not** include any other `scriptsaber` code block.",
        "- Preserve existing comments and unrelated sections unless my request asks to change them.",
        "- Return no text outside the code block.",
      ]
    : [
        "## Required Reply Format (Studio Logical Commands)",
        "",
        `- Return **only** ScriptSaber Studio logical commands (one command per line, plain text or inside a single fenced code block). Current base revision is \`${currentRevision}\`.`,
        "- Use `sourceByteLength` as the exact end-of-file offset in the original UTF-8 bytes, including any BOM and existing line endings. If the file has no final line ending, the source block adds a separator LF before the closing Markdown fence. Exclude that LF from byte offsets.",
        "- Use these commands.",
        `  - \`replace-text ${currentRevision} [{"start":<utf8_byte_start>,"end":<utf8_byte_end>,"text":"..."}]\` (group independent edits in one array and use offsets in the original UTF-8 bytes, including BOM and line endings)`,
        `  - \`paste-source ${currentRevision} "<json_escaped_full_source>"\``,
        "  - `step <stop_number>`",
        "  - `frame on` / `frame off`",
        "  - `speed left <m/s>` / `speed right <m/s>`",
        "  - `pose left|right set <true|false> <x_m> <y_m> <z_m> <rx_deg> <ry_deg> <rz_deg>`",
        "- Do **not** include explanations inside the command block or invent undocumented commands.",
      ];

  const sections = [
    `You are assisting with editing the ScriptSaber file ${inlineCode(documentName)} in ScriptSaber Studio.`,
    "## Request",
    requestText,
    formatInstructions.join("\n"),
  ];
  if (diagnostics.length > 0) {
    sections.push("## Current Diagnostics", fencedCode("text", formatDiagnostics(source, diagnostics)));
  }
  sections.push("## ScriptSaber DSL Reference", DSL_REFERENCE, "## Verified Examples");
  const current = comparableSource(source);
  const examples = VERIFIED_EXAMPLES.filter((example) => comparableSource(example.source) !== current).slice(0, 2);
  for (const example of examples) {
    sections.push(`### ${example.title}`, fencedCode("scriptsaber", example.source));
  }
  if (replyFormat === "commands") {
    const sourceByteLength = new TextEncoder().encode(source).byteLength;
    const state = JSON.stringify({ currentRevision, sourceByteLength, ...commandContext }, null, 2);
    sections.push("## Studio Command Context", fencedCode("json", state));
  }
  sections.push("## Current Source", fencedCode("scriptsaber", source));
  return sections.join("\n\n") + "\n";
}

function comparableSource(source: string): string {
  return normalizeEditorText(source).replace(/^\ufeff/, "").trimEnd();
}

function formatDiagnostics(source: string, diagnostics: readonly StudioDiagnostic[]): string {
  const lines = source.replace(/^\ufeff/, "").split(/\r\n|\r|\n/);
  return diagnostics.map(({ line, column, message }) => {
    const summary = `Line ${line}, column ${column}: ${message}`;
    const excerpt = lines[line - 1];
    return excerpt === undefined ? summary : `${summary}\n  ${line} | ${excerpt}`;
  }).join("\n\n");
}

function inlineCode(text: string): string {
  const label = text.replace(/[\r\n]+/g, " ");
  const fence = backtickFence(label, 1);
  const body = fence.length === 1 ? label : ` ${label} `;
  return `${fence}${body}${fence}`;
}

function fencedCode(language: string, body: string): string {
  const fence = backtickFence(body, 3);
  const newline = body.length > 0 && !body.endsWith("\r") && !body.endsWith("\n") ? "\n" : "";
  return `${fence}${language}\n${body}${newline}${fence}`;
}

function backtickFence(text: string, minimum: number): string {
  let length = minimum;
  for (const [run] of text.matchAll(/`+/g)) length = Math.max(length, run.length + 1);
  return "`".repeat(length);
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
  extension: ".md" | ".toml" | ".png",
): string {
  const stem = documentName.replace(/\.scriptsaber$/i, "").trim() || "scriptsaber-studio";
  const suffix = { ".md": "-ai-prompt.md", ".toml": "-session.toml", ".png": "-preview.png" }[extension];
  return `${stem}${suffix}`;
}
