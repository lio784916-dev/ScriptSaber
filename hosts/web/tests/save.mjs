import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

export async function checkCatalogLimits(browser, url, check) {
  const context = await browser.newContext();
  try {
    const tabs = await Promise.all([context.newPage(), context.newPage()]);
    for (const tab of tabs) {
      await tab.goto(url + "guide.html");
      await tab.evaluate(async () => {
        const { BrowserIo } = await import("./src/io.js");
        const { ACTION_SAVE_SOURCE } = await import("./src/abi.generated.js");
        const io = new BrowserIo({ catalog() {}, register() {} });
        await io.restore();
        window.saveTest = {
          io,
          save: async (id, source, intent) => {
            const bytes = new TextEncoder().encode(JSON.stringify({ id, source, intent }));
            try {
              await io.perform({ kind: ACTION_SAVE_SOURCE, bytes });
              return "saved";
            } catch (error) {
              return error.message;
            }
          },
        };
      });
    }
    const race = await Promise.all(tabs.map((tab, i) =>
      tab.evaluate(i => saveTest.save("race.scriptsaber", String(i), "create"), i)));
    const winner = race.indexOf("saved");
    assert(winner >= 0 && race[1 - winner].includes("already exists"), JSON.stringify(race));
    const observed = await tabs[0].evaluate(async () => {
      const { io, save } = saveTest;
      const db = io.db;
      const bytes = text => new TextEncoder().encode(text);
      const read = key => new Promise((resolve, reject) => {
        const req = db.transaction("files").objectStore("files").get(key);
        req.onerror = () => reject(req.error);
        req.onsuccess = () => resolve(req.result ? new TextDecoder().decode(req.result) : null);
      });
      const storedWinner = await read("race.scriptsaber");
      // Each key is serialized twice. Include a multibyte character and an escaped quote.
      const name = (i, width) => '測"' + String(i).padStart(width - 17, "a") + ".scriptsaber";
      await new Promise((resolve, reject) => {
        const tx = db.transaction("files", "readwrite");
        tx.oncomplete = resolve;
        tx.onabort = () => reject(tx.error);
        const store = tx.objectStore("files");
        store.delete("race.scriptsaber");
        store.put(bytes('{"version":1}'), "");
        store.put(bytes("adjusted"), "adjusted/" + "0".repeat(64) + ".scriptsaber");
        for (let i = 0; i < 4095; i++) store.add(bytes("prior"), name(i, 246));
      });
      const large = name(4095, 246), fits = name(4095, 245);
      const sizeError = await save(large, "over", "create");
      const created = await save(fits, "first", "create");
      const updated = await save(fits, "second", "update");
      const countError = await save("one-more.scriptsaber", "over", "create");
      const unknown = await save(fits, "invalid");
      return { storedWinner, sizeError, created, updated, countError, unknown,
        over: await read(large), extra: await read("one-more.scriptsaber"), kept: await read(fits) };
    });
    check("simultaneous-create-and-catalog-boundaries", { race, ...observed },
      observed.storedWinner === String(winner) && observed.sizeError.includes("2 MiB")
      && observed.created === "saved" && observed.updated === "saved" && observed.countError.includes("4096")
      && observed.unknown.includes("Invalid source") && observed.over === null && observed.extra === null
      && observed.kept === "second");
    const recovery = await tabs[0].evaluate(async () => {
      const { BrowserIo } = await import("./src/io.js");
      const { Runtime, encode, utf8 } = await import("./src/abi.js");
      const { ACTION_SAVE_STATE, ACTION_SAVE_ADJUSTED } = await import("./src/abi.generated.js");
      const db = saveTest.io.db;
      const seed = operation => new Promise((resolve, reject) => {
        const tx = db.transaction("files", "readwrite");
        tx.oncomplete = () => resolve();
        tx.onabort = () => reject(tx.error);
        operation(tx.objectStore("files"));
      });
      const runtime = await Runtime.open(new URL("./scriptsaber.wasm", location.href));
      const attempt = async operation => {
        try { await operation(); return "unexpected success"; }
        catch (error) { return error.message; }
      };
      const id = "protected.scriptsaber";
      const prior = encode.encode("blade {} grip {} trail {}");
      const write = io => io.perform({ kind: ACTION_SAVE_STATE, bytes: encode.encode('{"version":1}') });
      const blocked = [];
      const reasons = [];
      const refuse = async () => {
        const io = new BrowserIo(runtime);
        reasons.push(await attempt(() => io.restore()));
        blocked.push(io);
      };
      try {
        await seed(store => store.add(prior, id));
        await refuse();
        const staleWrite = await attempt(() => write(saveTest.io));
        await seed(store => {
          store.delete(id);
          store.delete('測"' + "4095".padStart(245 - 17, "a") + ".scriptsaber");
          store.add(prior, "b".repeat(234) + ".scriptsaber");
        });
        await refuse();
        // Replace only this isolated test fixture, simulating an externally corrected catalog.
        await seed(store => {
          store.clear();
          store.add(prior, id);
          store.add(encode.encode('{"version":99}'), "");
        });
        await refuse();
        await seed(store => store.put(encode.encode('{"version":1}'), ""));
        const failures = [];
        for (const io of blocked) {
          failures.push(await attempt(() => write(io)));
          failures.push(await attempt(() => io.saveSource({ id, intent: "update", source: "overwrite" })));
          failures.push(await attempt(() => io.import([new File([prior], "new.scriptsaber")])));
          failures.push(await attempt(() => io.perform({ kind: ACTION_SAVE_ADJUSTED,
            bytes: encode.encode(JSON.stringify({ parentContentId: "0".repeat(64), source: "changed" })) })));
        }
        const fresh = new BrowserIo(runtime);
        await fresh.restore();
        await write(fresh);
        const viewer = () => {
          const ptr = runtime.region("viewer", 8192), count = runtime.region("count", 4);
          if (runtime.call("viewer_state", ptr, 8192, count)) throw new Error("Viewer query failed");
          return JSON.parse(utf8.decode(runtime.bytes(ptr, runtime.words(count, 1)[0])));
        };
        const parent = viewer().contentId;
        const key = `adjusted/${parent}.scriptsaber`;
        const adjusted = [];
        for (const source of [`meta {"adjustedFrom":"${parent}"} blade { let body = box(1mm,2mm,3mm) } grip {} trail {}`, "broken", null]) {
          await seed(store => source ? store.put(encode.encode(source), key) : store.delete(key));
          await fresh.sync();
          adjusted.push(viewer().adjusted);
        }
        const restoredParent = viewer().contentId === parent;
        fresh.db.close();
        return { reasons, staleWrite, failures, count: fresh.files.size, kept: utf8.decode(fresh.files.get(id)), adjusted, restoredParent };
      } finally {
        runtime.dispose();
      }
    });
    check("rescan-adjusted-sources", recovery.adjusted,
      recovery.adjusted.join() === "true,true,false" && recovery.restoredParent);
    check("restore-rejection-blocks-writes-until-reload", recovery,
      recovery.reasons[0].includes("4096") && recovery.reasons[1].includes("2 MiB")
      && recovery.reasons[2].includes("load state") && recovery.staleWrite.includes("4096")
      && recovery.failures.every(message => message.includes("unavailable"))
      && recovery.count === 1 && recovery.kept === "blade {} grip {} trail {}");
  } finally {
    await context.close();
  }
}

export async function checkSaveConflicts({
  page, context, drop, check, selected, stored, waitForStorage, reload, state, wait, downloads, tab, workArea, cell,
}) {
  const { left, right } = workArea();
  const button = index => page.mouse.click(cell([2.5, 1, 1], index, left, right - left - 82), 77);
  const prefixName = async prefix => {
    const id = prefix + (await state()).viewer.source.file;
    await button(0);
    await page.keyboard.press("Home");
    await page.keyboard.insertText(prefix);
    await wait(name => scriptSaberTest.read().viewer.source.file === name, id);
    return id;
  };
  const edit = async marker => {
    await page.mouse.click(left + 120, 158);
    await page.keyboard.press("End");
    await page.keyboard.insertText(marker);
    await wait(text => scriptSaberTest.read().viewer.source.source.includes(text), marker);
    return (await state()).viewer.source.source;
  };
  const save = async (id, source) => {
    const next = page.waitForEvent("download", { timeout: 6000 });
    await button(1);
    const file = await next;
    assert.equal(file.suggestedFilename(), id);
    assert.equal(await readFile(await file.path(), "utf8"), source);
    await wait(() => !scriptSaberTest.read().viewer.source.dirty);
    await selected(id);
    assert.equal(await stored(id), source);
  };
  const conflict = async (message, draft) => {
    const count = downloads.length;
    const before = (await state()).viewer.settings.selected;
    await button(1);
    await wait(text => scriptSaberTest.read().viewer.source.status.includes(text), message);
    const { viewer } = await state();
    assert.equal(viewer.settings.selected, before);
    assert.equal(viewer.source.source, draft);
    assert(viewer.source.dirty);
    assert.equal(downloads.length, count);
  };

  await tab("source");
  await page.mouse.click(right - 39, 77);
  await wait(() => scriptSaberTest.read().viewer.source.file.startsWith("saber-edit"));
  const id = (await state()).viewer.source.file;
  const draft = await edit(" // unsaved");
  const other = await context.newPage();
  const prior = "// other tab\n" + draft;
  try {
    await other.goto(page.url());
    await other.locator('[role="status"]').waitFor({ state: "hidden", timeout: 10000 });
    await drop(id, Buffer.from(prior), other);
    await waitForStorage(id, value => value === prior);
    await page.bringToFront();
    await conflict("already exists", draft);
    assert.equal(await stored(id), prior);
    const copy = await prefixName("Retry-");
    await save(copy, draft);
    const updated = await edit(" // update");
    await save(copy, updated);
    const next = await edit(" // missing");
    await other.evaluate(name => new Promise((resolve, reject) => {
      const open = indexedDB.open(`ScriptSaber ${location.pathname}`, 1);
      open.onerror = () => reject(open.error);
      open.onsuccess = () => {
        const db = open.result;
        const tx = db.transaction("files", "readwrite");
        tx.objectStore("files").delete(name);
        tx.oncomplete = () => { db.close(); resolve(); };
        tx.onabort = () => { db.close(); reject(tx.error); };
      };
    }), copy);
    await conflict("original file is missing", next);
    assert.equal(await stored(copy), null);
    const recovered = await prefixName("Recovered-");
    await save(recovered, next);
    await waitForStorage("", value => value && JSON.parse(value).selected === recovered);
    await reload();
    await selected(recovered);
    check("save-collision-missing-update-and-retry", { id, copy, recovered },
      await stored(id) === prior && await stored(copy) === null && await stored(recovered) === next);
  } finally {
    await other.close();
  }
}
