import { readFile, realpath, stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, isAbsolute, relative, resolve, sep } from "node:path";

const subpath = "/ScriptSaber/";
const contentTypes = new Map([
  [".css", "text/css; charset=utf-8"],
  [".html", "text/html; charset=utf-8"],
  [".ico", "image/x-icon"],
  [".js", "text/javascript; charset=utf-8"],
  [".json", "application/json; charset=utf-8"],
  [".png", "image/png"],
  [".svg", "image/svg+xml"],
  [".wasm", "application/wasm"],
  [".woff2", "font/woff2"],
]);

function isInside(directory, path) {
  const child = relative(directory, path);
  return child !== "" && child !== ".." && !child.startsWith(`..${sep}`) && !isAbsolute(child);
}

export async function serveDist(dist, signal, log) {
  const directory = await realpath(dist);
  if (!(await stat(resolve(directory, "index.html"))).isFile()) {
    throw new Error(`Build Studio dist before running WebHarness: ${dist}`);
  }

  const server = createServer(async (request, response) => {
    let status = 404;
    try {
      const pathname = decodeURIComponent(new URL(request.url, "http://127.0.0.1").pathname);
      if (!pathname.startsWith(subpath)) return;
      if (request.method !== "GET" && request.method !== "HEAD") {
        status = 405;
        return;
      }

      const candidate = resolve(directory, pathname.slice(subpath.length) || "index.html");
      if (!isInside(directory, candidate)) return;
      const file = await realpath(candidate);
      if (!isInside(directory, file) || !(await stat(file)).isFile()) return;

      const content = await readFile(file);
      status = 200;
      response.writeHead(status, {
        "Cache-Control": "no-store",
        "Content-Length": content.byteLength,
        "Content-Type": contentTypes.get(extname(file)) ?? "application/octet-stream",
      });
      response.end(request.method === "HEAD" ? undefined : content);
    } catch (error) {
      if (error instanceof URIError) {
        status = 400;
      } else if (error.code !== "ENOENT" && error.code !== "ENOTDIR") {
        status = 500;
        log("server.error", error.stack ?? String(error));
      }
    } finally {
      log("http", { method: request.method, url: request.url, status });
      if (!response.destroyed && !response.writableEnded) response.writeHead(status).end();
    }
  });

  await new Promise((complete, fail) => {
    server.once("error", fail);
    server.listen({ host: "127.0.0.1", port: 0, signal }, () => {
      server.off("error", fail);
      complete();
    });
  });
  server.on("error", error => log("server.error", error.stack ?? String(error)));
  const url = new URL(subpath, `http://127.0.0.1:${server.address().port}`);
  return {
    url,
    close: () => new Promise((complete, fail) => {
      server.close(error => {
        if (error && error.code !== "ERR_SERVER_NOT_RUNNING") fail(error);
        else complete();
      });
      server.closeAllConnections();
    }),
  };
}
