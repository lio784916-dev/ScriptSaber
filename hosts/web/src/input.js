import { encode } from "./abi.js";
import {
  INPUT_FOCUS_LOST, INPUT_KEY, INPUT_MOVE, INPUT_PREEDIT, INPUT_PRESS,
  INPUT_RELEASE, INPUT_SCROLL, INPUT_TEXT, KEY_BACKSPACE, KEY_COMPLETE,
  KEY_COPY, KEY_CUT, KEY_DELETE, KEY_DOWN, KEY_END,
  KEY_ENTER, KEY_ESCAPE, KEY_HOME, KEY_LEFT, KEY_PASTE,
  KEY_REDO, KEY_RIGHT, KEY_SELECT_ALL, KEY_SELECT_DOWN, KEY_SELECT_END,
  KEY_SELECT_HOME, KEY_SELECT_LEFT, KEY_SELECT_RIGHT, KEY_SELECT_UP, KEY_TAB,
  KEY_UNDO, KEY_UP, MAX_SOURCE_BYTES, KEY_EDIT_VALUE, POINTER_CTRL, POINTER_SHIFT,
} from "./abi.generated.js";

const keys = new Map([
  ["F2", KEY_EDIT_VALUE],
  ["Backspace", KEY_BACKSPACE], ["Delete", KEY_DELETE], ["ArrowLeft", KEY_LEFT], ["ArrowRight", KEY_RIGHT], ["Home", KEY_HOME],
  ["End", KEY_END], ["Enter", KEY_ENTER], ["ArrowUp", KEY_UP], ["ArrowDown", KEY_DOWN], ["Tab", KEY_TAB],
]);
const selectKeys = new Map([
  ["ArrowLeft", KEY_SELECT_LEFT], ["ArrowRight", KEY_SELECT_RIGHT], ["ArrowUp", KEY_SELECT_UP], ["ArrowDown", KEY_SELECT_DOWN], ["Home", KEY_SELECT_HOME], ["End", KEY_SELECT_END],
]);

export function connectInput(canvas, textarea, runtime, io, update, report) {
  let pointer = null;
  let textFocused = false;
  let composing = false;
  let justCommitted;
  let suspended = false;
  const queue = (...args) => {
    if (!suspended) runtime.input(...args);
  };
  const key = code => queue(INPUT_KEY, code);
  const text = (kind, value) => {
    if (encode.encode(value).length > MAX_SOURCE_BYTES) {
      report("Text input exceeds 64 KiB");
      return;
    }
    queue(kind, 0, 0, 0, 0, value);
  };

  function resetComposition() {
    composing = false;
    justCommitted = undefined;
    textarea.value = "";
  }

  function focusLost() {
    if (pointer !== null && canvas.hasPointerCapture(pointer)) canvas.releasePointerCapture(pointer);
    pointer = null;
    resetComposition();
    queue(INPUT_FOCUS_LOST);
    update();
  }

  function point(event, kind, value = 0) {
    const rect = canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const modifiers = (event.ctrlKey || event.metaKey ? POINTER_CTRL : 0) | (event.shiftKey ? POINTER_SHIFT : 0);
    queue(kind, modifiers, (event.clientX - rect.left) / rect.width,
      (event.clientY - rect.top) / rect.height, value);
  }

  canvas.addEventListener("pointerdown", event => {
    if (suspended || !event.isPrimary || event.button !== 0 || pointer !== null) return;
    event.preventDefault();
    if (document.activeElement !== textarea) canvas.focus({ preventScroll: true });
    pointer = event.pointerId;
    canvas.setPointerCapture(pointer);
    textarea.style.left = `${event.clientX}px`;
    textarea.style.top = `${event.clientY}px`;
    point(event, INPUT_PRESS);
    update();
  });
  canvas.addEventListener("pointermove", event => {
    if (!event.isPrimary || (pointer !== null && event.pointerId !== pointer)) return;
    point(event, INPUT_MOVE);
  });
  canvas.addEventListener("pointerleave", event => {
    if (pointer === null && event.isPrimary) queue(INPUT_MOVE, 0, -1, -1);
  });
  canvas.addEventListener("pointerup", event => {
    if (event.pointerId !== pointer) return;
    pointer = null;
    point(event, INPUT_RELEASE);
    update();
  });
  canvas.addEventListener("pointercancel", event => {
    if (event.pointerId === pointer) focusLost();
  });
  canvas.addEventListener("lostpointercapture", event => {
    if (event.pointerId === pointer) focusLost();
  });
  canvas.addEventListener("wheel", event => {
    event.preventDefault();
    const scale = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? canvas.clientHeight : 1;
    point(event, INPUT_SCROLL, event.deltaY * scale);
  }, { passive: false });

  window.addEventListener("blur", focusLost);
  textarea.addEventListener("blur", () => {
    if (textFocused) focusLost();
  });
  textarea.addEventListener("keydown", event => {
    if (composing || event.isComposing || event.keyCode === 229) return;
    let code;
    if (event.ctrlKey || event.metaKey) {
      const name = event.key.toLowerCase();
      if (name === "a") code = KEY_SELECT_ALL;
      if (name === "z") code = event.shiftKey ? KEY_REDO : KEY_UNDO;
      if (name === "y") code = KEY_REDO;
      if (event.code === "Space") code = KEY_COMPLETE;
    } else {
      code = (event.shiftKey ? selectKeys.get(event.key) : undefined) ?? keys.get(event.key);
    }
    if (code === undefined) return;
    event.preventDefault();
    key(code);
    update();
  });

  textarea.addEventListener("compositionstart", () => {
    if (suspended) return;
    composing = true;
    justCommitted = undefined;
  });
  textarea.addEventListener("compositionupdate", event => {
    if (!composing) return;
    text(INPUT_PREEDIT, event.data);
    update();
  });
  textarea.addEventListener("compositionend", event => {
    if (!composing) return;
    composing = false;
    text(INPUT_PREEDIT, "");
    if (event.data) text(INPUT_TEXT, event.data);
    justCommitted = event.data;
    textarea.value = "";
    setTimeout(() => { justCommitted = undefined; }, 0);
    update();
  });
  textarea.addEventListener("beforeinput", event => {
    if (composing || event.isComposing) return;
    const type = event.inputType;
    if (type === "historyUndo") key(KEY_UNDO);
    else if (type === "historyRedo") key(KEY_REDO);
    else if (type === "deleteContentBackward") key(KEY_BACKSPACE);
    else if (type === "deleteContentForward") key(KEY_DELETE);
    else if (type === "insertLineBreak" || type === "insertParagraph") key(KEY_ENTER);
    else if (type !== "insertFromPaste" && event.data && event.data !== justCommitted) text(INPUT_TEXT, event.data);
    event.preventDefault();
    if (!event.cancelable && event.data) textarea.value = "";
    update();
  });
  // Composition and some mobile inputs can change the native value despite beforeinput.
  textarea.addEventListener("input", () => { if (!composing) textarea.value = ""; });

  for (const [event, code] of [["copy", KEY_COPY], ["paste", KEY_PASTE], ["cut", KEY_CUT]]) {
    textarea.addEventListener(event, action => {
      if (composing || !action.clipboardData) return;
      action.preventDefault();
      key(code);
      update(action);
    });
  }

  window.addEventListener("dragover", event => {
    if (!event.dataTransfer.types.includes("Files")) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
  });
  window.addEventListener("drop", event => {
    if (!event.dataTransfer.files.length) return;
    event.preventDefault();
    if (suspended) return;
    io.import([...event.dataTransfer.files])
      .catch(error => report(error.message || String(error)))
      .finally(() => update());
  });

  function focus(focused) {
    suspended = false;
    if (textFocused === focused) return;
    textFocused = focused;
    if (focused) {
      if (document.hasFocus()) textarea.focus({ preventScroll: true });
    } else {
      resetComposition();
      textarea.blur();
    }
  }

  function suspend() {
    if (suspended) return;
    focusLost();
    suspended = true;
    textFocused = false;
    textarea.blur();
  }

  return {
    focus, suspend,
    get composing() { return composing; },
    get pointerActive() { return pointer !== null; },
    escape() {
      key(KEY_ESCAPE);
      update();
    },
  };
}
