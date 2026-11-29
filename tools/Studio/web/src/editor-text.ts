interface Boundary {
  editor: number;
  source: number;
  byte: number;
}

export interface EditorChange {
  from: number;
  to: number;
  insert: string;
}

export interface EditorChangeRange {
  fromA: number;
  toA: number;
  fromB: number;
  toB: number;
}

export interface ByteReplacement {
  start: number;
  end: number;
  text: string;
}

interface Piece {
  text: string;
  range?: Pick<ByteReplacement, "start" | "end">;
}

const lineBreak = /\r\n|\r|\n/g;

export function normalizeEditorText(source: string): string {
  return source.replace(/\r\n?/g, "\n");
}

/** Expand CodeMirror's UTF-16 changes to complete scalars on both sides. */
export function scalarEditorChanges(
  before: string, after: string, ranges: readonly EditorChangeRange[],
): EditorChange[] {
  const expanded: EditorChangeRange[] = [];
  for (const { fromA, toA, fromB, toB } of ranges) {
    // EditContext may retain either half of a changed surrogate pair.
    const left = splitsScalar(before, fromA) || splitsScalar(after, fromB) ? 1 : 0;
    const right = splitsScalar(before, toA) || splitsScalar(after, toB) ? 1 : 0;
    let range = {
      fromA: Math.max(0, fromA - left), toA: Math.min(before.length, toA + right),
      fromB: Math.max(0, fromB - left), toB: Math.min(after.length, toB + right),
    };
    let previous = expanded.at(-1);
    while (previous && (range.fromA < previous.toA || range.fromB < previous.toB)) {
      range = {
        fromA: Math.min(previous.fromA, range.fromA), toA: Math.max(previous.toA, range.toA),
        fromB: Math.min(previous.fromB, range.fromB), toB: Math.max(previous.toB, range.toB),
      };
      expanded.pop();
      previous = expanded.at(-1);
    }
    expanded.push(range);
  }
  return expanded.map(({ fromA, toA, fromB, toB }) => {
    const insert = after.slice(fromB, toB);
    if (/[\ud800-\udfff]/u.test(insert)) {
      throw new RangeError("Complete or remove the incomplete Unicode character to apply the edit.");
    }
    return { from: fromA, to: toA, insert };
  });
}

function splitsScalar(text: string, offset: number): boolean {
  const high = text.charCodeAt(offset - 1);
  const low = text.charCodeAt(offset);
  return high >= 0xd800 && high <= 0xdbff && low >= 0xdc00 && low <= 0xdfff;
}

/** The original UTF-8 source and its LF-normalized CodeMirror coordinates. */
export class EditorText {
  readonly source: string;
  readonly editor: string;
  private readonly boundaries: Boundary[] = [{ editor: 0, source: 0, byte: 0 }];

  constructor(source: string) {
    this.source = source;
    this.editor = normalizeEditorText(source);
    let editor = 0;
    let byte = 0;
    for (let offset = 0; offset < source.length; ) {
      const scalar = source.codePointAt(offset)!;
      const width = scalar >= 0x10000 ? 2 : 1;
      const crlf = source.startsWith("\r\n", offset);
      offset += crlf ? 2 : width;
      editor += width;
      byte += crlf ? 2 : scalar < 0x80 ? 1 : scalar < 0x800 ? 2 : scalar < 0x10000 ? 3 : 4;
      this.boundaries.push({ editor, source: offset, byte });
    }
  }

  byteAt(editor: number): number | undefined {
    const boundary = this.boundaries[this.lowerBound("editor", editor)];
    return boundary?.editor === editor ? boundary.byte : undefined;
  }

  editorAt(byte: number, bias: -1 | 0 | 1 = 0): number | undefined {
    const index = this.lowerBound("byte", byte);
    const after = this.boundaries[index];
    if (after?.byte === byte) return after.editor;
    if (index > 0 && after) {
      if (bias < 0) return this.boundaries[index - 1].editor;
      if (bias > 0) return after.editor;
    }
    return undefined;
  }

  apply(changes: readonly EditorChange[]): { source: EditorText; replacements: ByteReplacement[] } {
    const pieces: Piece[] = [];
    let offset = 0;
    for (const { from, to, insert } of changes) {
      const start = this.editorBoundary(from);
      const end = this.editorBoundary(to);
      const normalized = normalizeEditorText(insert);
      if (normalized === this.editor.slice(from, to)) continue;
      const oldBreaks = this.source.slice(start.source, end.source).match(lineBreak) ?? [];
      const followingBreak = this.source.slice(end.source).match(lineBreak)?.[0];
      const precedingBreak = this.source.slice(0, start.source).match(lineBreak)?.at(-1);
      const defaultBreak = oldBreaks.at(-1) ?? followingBreak ?? precedingBreak ?? "\n";
      pieces.push(
        { text: this.source.slice(offset, start.source) },
        {
          text: restoreLineBreaks(normalized, oldBreaks, defaultBreak),
          range: { start: start.byte, end: end.byte },
        },
      );
      offset = end.source;
    }
    if (pieces.length === 0) return { source: this, replacements: [] };
    pieces.push({ text: this.source.slice(offset) });
    separateLineBreaks(pieces);
    const replacements = pieces.flatMap(piece => piece.range ? [{ ...piece.range, text: piece.text }] : []);
    return { source: new EditorText(pieces.map(piece => piece.text).join("")), replacements };
  }

  private editorBoundary(position: number): Boundary {
    const boundary = this.boundaries[this.lowerBound("editor", position)];
    if (boundary?.editor !== position) throw new RangeError("The edit splits a Unicode character.");
    return boundary;
  }

  private lowerBound(coordinate: "editor" | "byte", position: number): number {
    let start = 0;
    let end = this.boundaries.length;
    while (start < end) {
      const middle = Math.floor((start + end) / 2);
      if (this.boundaries[middle][coordinate] < position) start = middle + 1;
      else end = middle;
    }
    return start;
  }
}

function restoreLineBreaks(text: string, previous: string[], fallback: string): string {
  const lines = text.split("\n");
  let source = lines[0];
  for (let index = 1; index < lines.length; index++) {
    const lineBreak = previous[index - 1] ?? fallback;
    if (source.endsWith("\r") && lineBreak === "\n") source += "\r";
    source += lineBreak + lines[index];
  }
  return source;
}

function separateLineBreaks(pieces: Piece[]): void {
  let previous: Piece | undefined;
  let deletion: Piece | undefined;
  for (const piece of pieces) {
    if (!piece.text) {
      if (piece.range) deletion = piece;
      continue;
    }
    // Keep two logical line breaks when an edit brings bare CR and LF together.
    if (previous?.text.endsWith("\r") && piece.text.startsWith("\n")) {
      if (piece.range) piece.text = `\r${piece.text}`;
      else if (previous.range) previous.text += "\r";
      else if (deletion) deletion.text = "\r";
    }
    previous = piece;
    deletion = undefined;
  }
}
