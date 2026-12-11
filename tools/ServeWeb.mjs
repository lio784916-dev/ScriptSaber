import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("../target/web/dist", import.meta.url)));
const types = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".wasm": "application/wasm",
  ".txt": "text/plain; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
};

if (!existsSync(resolve(root, "index.html"))) {
  console.error("target/web/dist/index.html was not found.");
  console.error("Build the Web app first: node hosts/web/build.mjs --offline");
  process.exit(1);
}

const server = createServer(async (req, res) => {
  const pathname = new URL(req.url ?? "/", "http://127.0.0.1").pathname;
  const rel = pathname === "/" ? "index.html" : pathname.replace(/^\/+/, "");
  const file = resolve(root, normalize(rel));
  if (!file.startsWith(root)) {
    res.writeHead(403).end("Forbidden");
    return;
  }
  try {
    const data = await readFile(file);
    res.writeHead(200, { "Content-Type": types[extname(file)] ?? "application/octet-stream" });
    res.end(data);
  } catch {
    res.writeHead(404).end("Not found");
  }
});

function openBrowser(url) {
  if (process.platform === "win32") {
    spawn("cmd", ["/c", "start", "", url], { detached: true, stdio: "ignore" }).unref();
  } else if (process.platform === "darwin") {
    spawn("open", [url], { detached: true, stdio: "ignore" }).unref();
  } else {
    spawn("xdg-open", [url], { detached: true, stdio: "ignore" }).unref();
  }
}

const shouldOpen = process.argv.includes("--open");

function start(port) {
  server.once("error", error => {
    if (error.code === "EADDRINUSE" && port !== 0) {
      start(0);
      return;
    }
    console.error(error.message || String(error));
    process.exit(1);
  });
  server.listen(port, "127.0.0.1", () => {
    const { port: bound } = server.address();
    const url = `http://127.0.0.1:${bound}/`;
    console.log(`ScriptSaber Web preview: ${url}`);
    console.log("Close this window (or press Ctrl+C) to stop the server.");
    if (shouldOpen) openBrowser(url);
  });
}

start(4173);
