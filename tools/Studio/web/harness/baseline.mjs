import { readBrowserProbe } from "./browser-probe.mjs";

const exampleIds = [
  "green-prism", "blade-and-grip", "etched-saber",
  "compact-prism-core", "etched-blade", "etched-saber-motion", "etched-saber-static",
];

export const baselineGates = {
  "studio-ready": "The Studio reports ready",
  "wasm-initialized": "A successful WASM response and a successful WebAssembly instantiation",
  "built-in-examples": "The seven official example IDs, with Etched Saber selected",
  "pane-layout": "Visible, non-overlapping panes inside the viewport with no horizontal overflow and more width for source than preview",
  "preview-framing": "The desktop and stacked canvases are portrait and show two centered, level, separate, vertical silhouettes with narrower tips above the grips",
  "webgl2-context": "An active WebGL2 context on the preview canvas",
  "webgl2-program-link": "At least one link attempt, all successful",
  "webgl2-foreground-pixels": "A draw with at least 250 visible non-black pixels that differ from the clear color",
};

export function measureWebGlStatus(gl, gate) {
  gate("webgl2-context", gl ? { version: gl.version, lost: gl.lost } : null,
    gl?.version?.startsWith("WebGL 2.0") && gl.lost === false);
  gate("webgl2-program-link", gl?.links ?? null,
    gl?.links.length > 0 && gl.links.every(program => program.linked));
}

export async function measureBaseline(page, successfulWasmResponses, gate) {
  const layout = await page.evaluate(() => {
    const tolerance = 1;
    const testIds = [
      "studio-toolbar", "editor-pane", "preview-pane", "diagnostics-pane", "studio-status",
    ];
    const viewport = { width: innerWidth, height: innerHeight, devicePixelRatio };

    function measure(testId) {
      const element = document.querySelector(`[data-testid="${testId}"]`);
      if (!element) return null;
      const { x, y, width, height, right, bottom } = element.getBoundingClientRect();
      const style = getComputedStyle(element);
      return {
        x, y, width, height, right, bottom,
        clientWidth: element.clientWidth, scrollWidth: element.scrollWidth,
        visible: style.visibility === "visible" && Number(style.opacity) > 0,
      };
    }

    const panes = Object.fromEntries(testIds.map(testId => [testId, measure(testId)]));
    const canvas = measure("preview-canvas");
    const outsideOrInvisible = Object.entries({ ...panes, canvas })
      .filter(([, rect]) => !rect || !rect.visible || rect.width <= 0 || rect.height <= 0 ||
        rect.x < -tolerance || rect.y < -tolerance || rect.right > innerWidth + tolerance ||
        rect.bottom > innerHeight + tolerance)
      .map(([name]) => name);

    const overlap = [];
    for (const [index, name] of testIds.entries()) {
      const a = panes[name];
      for (const other of testIds.slice(index + 1)) {
        const b = panes[other];
        if (!a || !b) continue;
        const width = Math.min(a.right, b.right) - Math.max(a.x, b.x);
        const height = Math.min(a.bottom, b.bottom) - Math.max(a.y, b.y);
        if (width > tolerance && height > tolerance) overlap.push({ panes: [name, other], width, height });
      }
    }

    const scrollers = {
      ...panes,
      document: { scrollWidth: document.documentElement.scrollWidth, clientWidth: innerWidth },
      body: { scrollWidth: document.body.scrollWidth, clientWidth: innerWidth },
    };
    const horizontalOverflow = Object.entries(scrollers)
      .filter(([, rect]) => rect && rect.scrollWidth > rect.clientWidth + tolerance)
      .map(([name, rect]) => ({ name, pixels: rect.scrollWidth - rect.clientWidth }));
    const preview = panes["preview-pane"];
    const canvasInPreview = Boolean(canvas && preview && canvas.x >= preview.x - tolerance &&
      canvas.y >= preview.y - tolerance && canvas.right <= preview.right + tolerance &&
      canvas.bottom <= preview.bottom + tolerance);

    return {
      viewport, panes, canvas, outsideOrInvisible, overlap, horizontalOverflow, canvasInPreview,
    };
  });
  gate("pane-layout", layout,
    layout.outsideOrInvisible.length === 0 && layout.overlap.length === 0 &&
    layout.horizontalOverflow.length === 0 && layout.canvasInPreview &&
    layout.panes["editor-pane"].width > layout.panes["preview-pane"].width);

  const startup = await page.evaluate(() => {
    const app = document.querySelector('[data-testid="studio-app"]');
    const select = document.querySelector('[data-testid="example-select"]');
    const status = document.querySelector('[data-testid="studio-status"]');
    return {
      ready: app?.dataset.ready ?? null,
      activeExample: app?.dataset.example ?? null,
      status: status?.textContent ?? null,
      options: select instanceof HTMLSelectElement ? Array.from(select.options, option => option.value) : null,
      gripLabel: select?.querySelector('option[value="blade-and-grip"]')?.textContent ?? null,
      selected: select instanceof HTMLSelectElement ? select.value : null,
    };
  });
  gate("studio-ready", { ready: startup.ready, status: startup.status }, startup.ready === "true");
  gate("built-in-examples", startup, startup.selected === "etched-saber" &&
    startup.activeExample === "etched-saber" && startup.gripLabel === "Blade and Grip" &&
    startup.options?.length === exampleIds.length &&
    exampleIds.every(id => startup.options.includes(id)));

  const probe = await readBrowserProbe(page);
  const instances = probe?.wasmInstances ?? null;
  gate("wasm-initialized", { instances, responses: successfulWasmResponses },
    instances?.length > 0 && successfulWasmResponses.length > 0);

  const gl = probe?.gl;
  measureWebGlStatus(gl, gate);
  gate("webgl2-foreground-pixels", gl ? { draws: gl.draws, frame: gl.frame } : null,
    gl?.draws > 0 && gl.frame?.width > 0 && gl.frame?.height > 0 && gl.frame?.foregroundPixels >= 250);
}

export async function measurePreviewFraming(page, gate) {
  const desktop = await previewFraming(page);
  const viewport = page.viewportSize();
  await page.setViewportSize({ width: 390, height: 844 });
  const stacked = await previewFraming(page);
  await page.setViewportSize(viewport);
  const restored = await previewFraming(page);

  gate("preview-framing", { desktop, stacked, restored },
    [desktop, stacked, restored].every(isUprightPair) && stacked.layout.stacked &&
    !stacked.layout.horizontalOverflow && restored.frame.hash === desktop.frame.hash);
}

async function previewFraming(page) {
  const layout = await page.evaluate(async () => {
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const canvas = document.querySelector('[data-testid="preview-canvas"]').getBoundingClientRect();
    const editor = document.querySelector('[data-testid="editor-pane"]').getBoundingClientRect();
    const diagnostics = document.querySelector('[data-testid="diagnostics-pane"]').getBoundingClientRect();
    return {
      width: canvas.width, height: canvas.height, stacked: canvas.top > Math.max(editor.bottom, diagnostics.bottom),
      horizontalOverflow: document.documentElement.scrollWidth > innerWidth,
    };
  });
  const { gl, silhouettes } = await readBrowserProbe(page, { measureSilhouettes: true });
  return { layout, frame: gl?.frame ?? null, silhouettes };
}

function isUprightPair({ layout, frame, silhouettes }) {
  const [left, right] = silhouettes ?? [];
  if (!frame || !left || !right) return false;
  const { width, height } = frame;
  return layout.width < layout.height && width === Math.round(layout.width) && height === Math.round(layout.height) &&
    left.right + width * 0.05 < right.left &&
    Math.abs(left.top - right.top) <= 2 && Math.abs(left.bottom - right.bottom) <= 2 &&
    Math.abs((left.left + right.right) / 2 - (width - 1) / 2) <= 2 &&
    [left, right].every(({ top, bottom, upper, lower }) =>
      Math.abs((top + bottom) / 2 - (height - 1) / 2) <= 2 && bottom - top >= height * 0.6 &&
      upper && lower && upper.width < lower.width * 0.75 && Math.abs(upper.centerX - lower.centerX) <= lower.width / 4);
}
