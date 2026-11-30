bridge => {
    const editor = document.querySelector(".cm-content");
    const canvas = document.getElementById("preview-canvas");
    const gl = canvas.getContext("webgl2");
    let draws = 0;
    let uploads = 0;
    let matrix = null;
    let fit = null;
    let glError = gl.NO_ERROR;
    const drawElements = gl.drawElements.bind(gl);
    gl.drawElements = (...args) => {
        draws += 1;
        drawElements(...args);
    };
    const bufferData = gl.bufferData.bind(gl);
    gl.bufferData = (...args) => {
        uploads += 1;
        bufferData(...args);
    };
    const uniformMatrix = gl.uniformMatrix4fv.bind(gl);
    gl.uniformMatrix4fv = (location, transpose, data) => {
        matrix = Array.from(data);
        const program = gl.getParameter(gl.CURRENT_PROGRAM);
        fit = Array.from(gl.getUniform(program, gl.getUniformLocation(program, "uFit")));
        uniformMatrix(location, transpose, data);
    };

    const composition = editor.editContext ?? editor;
    const endComposition = event => {
        if (event.data?.event !== "liveRelease") return;
        bridge.removeEventListener("message", endComposition);
        composition.dispatchEvent(new CompositionEvent("compositionend", {bubbles: true}));
    };
    bridge.addEventListener("message", endComposition);
    editor.focus({preventScroll: true});
    composition.dispatchEvent(new CompositionEvent("compositionstart", {bubbles: true}));

    const read = id => document.getElementById(id);
    const share = read("share-dialog");
    const closeShare = event => {
        if (event.data?.event !== "liveRelease" || !share.open) return;
        bridge.removeEventListener("message", closeShare);
        read("share-close").click();
    };
    bridge.addEventListener("message", closeShare);
    let openedShare = false;
    let previous;
    const inspect = () => {
        const {revision, displayedRevision, stop, example} = document.querySelector(".studio").dataset;
        if (revision === "2" && !openedShare && !read("open-share").disabled) {
            openedShare = true;
            read("open-share").click();
        }
        const lines = [...editor.querySelectorAll(".cm-line")];
        const selection = document.getSelection();
        const firstLine = lines[0];
        let caretColumn = null;
        if (firstLine?.contains(selection?.focusNode)) {
            const prefix = document.createRange();
            prefix.setStart(firstLine, 0);
            prefix.setEnd(selection.focusNode, selection.focusOffset);
            caretColumn = [...prefix.toString().replace(/^\uFEFF/, "")].length + 1;
        }
        glError ||= gl.getError();
        const observation = {
            revision: Number(revision), displayedRevision: Number(displayedRevision), stop: Number(stop),
            example: example ?? null, caretColumn,
            code: lines.map(line => line.textContent).join("\n"),
            name: read("document-name").textContent,
            dirty: !read("document-dirty").hidden,
            status: read("engine-status").textContent,
            undo: !read("undo").disabled,
            redo: !read("redo").disabled,
            frame: read("frame-enabled-toggle").checked,
            rightSpeed: read("speed-right-value").textContent,
            rightYaw: read("pose-right-rot-y").value,
            diagnostics: document.querySelectorAll('[data-testid="diagnostic-row"]').length,
            shareOpen: share.open,
            sharePrompt: share.open ? read("ai-prompt-output").value : null,
            step: Number(read("step-select").value),
            mode: read("preview-stage").dataset.viewMode,
            section: read("section-2d-svg").dataset.sectionState,
            sectionGeometry: read("section-2d-svg").querySelectorAll("polyline, polygon").length,
            canvas: canvas.dataset.renderState, draws, uploads, matrix, fit, glError,
        };
        const encoded = JSON.stringify(observation);
        if (encoded !== previous) bridge.postMessage({studioDesktopLive: observation});
        previous = encoded;
        requestAnimationFrame(inspect);
    };
    requestAnimationFrame(inspect);
}
