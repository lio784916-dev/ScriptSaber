export async function checkParticles(page, check) {
  const result = await page.evaluate(async () => {
    const { Runtime } = await import(new URL("src/abi.js", location.href));
    const { Renderer } = await import(new URL("src/renderer.js", location.href));
    const runtime = new Runtime(scriptSaberTest.exports);
    const size = 640;
    const renderer = new Renderer(new OffscreenCanvas(size, size));
    const gl = renderer.gl;
    const shapes = ["soft", "circle", "diamond", "spark", "ring"];
    const emitters = shapes.map((shape, i) =>
      `let dust${i}=point(x=15mm,y=80mm,z=${100 + 180 * i}mm,rate=0,size=140mm,
        stretch=0,color=#00FF00,lifetime=2s,shape=${shape},blend=${i % 2 ? "alpha" : "additive"},
        opacity=0.8,emission=0.5,bloom=1).burst(on=events.noteCut,count=1)`);
    runtime.viewport(1400, 800, 1);
    runtime.studioCommand("ai write",
      `blade {let body=box(2mm,2mm,1m)} grip {} trail {} particles {${emitters.join(" ")}}`);
    const sample = command => {
      runtime.studioCommand(command);
      runtime.step(0);
      renderer.updateScene(runtime);
      renderer.grid.count = 0;
      gl.clearColor(0.5, 0, 0, 1);
      gl.clear(gl.COLOR_BUFFER_BIT);
      renderer.drawPreview([0, 0, size, size]);
      const pixels = new Uint8Array(size * size * 4);
      gl.readPixels(0, 0, size, size, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
      const { eyeM, targetM, fov } = renderer.scene;
      const hands = [-1, 1].map(sign => {
        const scale = size / (2 * Math.tan(fov / 2) * (sign * 0.015 - eyeM[0]));
        return shapes.map((shape, i) => {
          const x = size / 2 - (0.08 - sign * 0.12) * scale;
          const y = size / 2 + (0.1 + i * 0.18 - targetM[2]) * scale;
          const channel = (u, v, component = 1) => {
            const offset = 4 * (Math.floor(y + v * 0.07 * scale) * size + Math.floor(x + u * 0.07 * scale));
            return pixels[offset + component];
          };
          return [channel(0, 0), channel(0.8, 0), channel(0.6, 0.6), channel(0, 0, 0)];
        });
      });
      return { hands, count: renderer.particles.count, additive: renderer.particles.additive, error: gl.getError() };
    };
    const frames = ["ai capture hand both", "ai event note-cut left", "ai event note-cut right"].map(sample);
    runtime.dispose();
    return frames;
  });
  for (const [active, frame] of result.entries()) {
    const pass = frame.hands.every((samples, hand) => {
      if (hand >= active) return samples.every(([center, edge, diagonal]) => Math.max(center, edge, diagonal) < 50);
      const [soft, circle, diamond, spark, ring] = samples;
      // Linear green is 0.4 before Bloom and about 0.6 after it. Only alpha attenuates red.
      return samples.slice(0, 4).every(([center]) => center > 185 && center < 215)
        && Math.abs(soft[3] - 128) < 4 && Math.abs(circle[3] - 59) < 5
        && ring[0] < 50 && ring[1] > 150 && circle[2] > 150 && diamond[2] < 50
        && soft[1] > 40 && spark[1] > soft[1];
    });
    check(`particle-burst-${active}`, frame, pass && frame.count === active * 30
      && frame.additive === active * 18 && frame.error === 0);
  }
}
