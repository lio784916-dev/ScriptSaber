import { encode, MAX_SOURCE_BYTES } from "./abi.js";

const keys = new Map([
  ["Backspace", 1], ["Delete", 2], ["ArrowLeft", 3], ["ArrowRight", 4], ["Home", 5],
  ["End", 6], ["Enter", 7], ["Escape", 8], ["ArrowUp", 11], ["ArrowDown", 12], ["Tab", 17],
]);
const selectKeys = new Map([
  ["ArrowLeft", 19], ["ArrowRight", 20], ["ArrowUp", 21], ["ArrowDown", 22], ["Home", 23], ["End", 24],
]);

export function connectInput(canvas, textarea, runtime, io, update, report) {
  let pointer = null;
  let textFocused = false;
  let composing = false;
  let justCommitted;
  const queue = (kind, code, x, y, value, text) => runtime.input(kind, code, x, y, value, text);
  const key = code => queue(4, code);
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
    queue(7);
    update();
  }

  function point(event, kind, value = 0) {
    const rect = canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    queue(kind, 0, (event.clientX - rect.left) / rect.width,
      (event.clientY - rect.top) / rect.height, value);
  }

  canvas.addEventListener("pointerdown", event => {
    if (!event.isPrimary || event.button !== 0 || pointer !== null) return;
    event.preventDefault();
    if (document.activeElement !== textarea) canvas.focus({ preventScroll: true });
    pointer = event.pointerId;
    canvas.setPointerCapture(pointer);
    textarea.style.left = `${event.clientX}px`;
    textarea.style.top = `${event.clientY}px`;
    point(event, 1);
    update();
  });
  canvas.addEventListener("pointermove", event => {
    if (!event.isPrimary || (pointer !== null && event.pointerId !== pointer)) return;
    point(event, 0);
  });
  canvas.addEventListener("pointerleave", event => {
    if (pointer === null && event.isPrimary) queue(0, 0, -1, -1);
  });
  canvas.addEventListener("pointerup", event => {
    if (event.pointerId !== pointer) return;
    pointer = null;
    point(event, 2);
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
    point(event, 3, event.deltaY * scale);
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
      if (name === "a") code = 13;
      if (name === "z") code = event.shiftKey ? 15 : 14;
      if (name === "y") code = 15;
      if (event.code === "Space") code = 16;
    } else {
      code = (event.shiftKey ? selectKeys.get(event.key) : undefined) ?? keys.get(event.key);
    }
    if (code === undefined) return;
    event.preventDefault();
    key(code);
    update();
  });

  textarea.addEventListener("compositionstart", () => {
    composing = true;
    justCommitted = undefined;
  });
  textarea.addEventListener("compositionupdate", event => {
    text(6, event.data);
    update();
  });
  textarea.addEventListener("compositionend", event => {
    composing = false;
    text(6, "");
    if (event.data) text(5, event.data);
    justCommitted = event.data;
    textarea.value = "";
    setTimeout(() => { justCommitted = undefined; }, 0);
    update();
  });
  textarea.addEventListener("beforeinput", event => {
    if (composing || event.isComposing) return;
    const type = event.inputType;
    if (type === "historyUndo") key(14);
    else if (type === "historyRedo") key(15);
    else if (type === "deleteContentBackward") key(1);
    else if (type === "deleteContentForward") key(2);
    else if (type === "insertLineBreak" || type === "insertParagraph") key(7);
    else if (type !== "insertFromPaste" && event.data && event.data !== justCommitted) text(5, event.data);
    event.preventDefault();
    if (!event.cancelable && event.data) textarea.value = "";
    update();
  });
  // Composition and some mobile inputs can change the native value despite beforeinput.
  textarea.addEventListener("input", () => { if (!composing) textarea.value = ""; });

  for (const [event, code] of [["copy", 9], ["paste", 10], ["cut", 18]]) {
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
    io.import([...event.dataTransfer.files])
      .catch(error => report(error.message || String(error)))
      .finally(() => update());
  });

  return focused => {
    if (textFocused === focused) return;
    textFocused = focused;
    if (focused) {
      if (document.hasFocus()) textarea.focus({ preventScroll: true });
    } else {
      resetComposition();
      textarea.blur();
    }
  };
}
