import { assetUrl } from "./src/releases.js";

const escape = value => value.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

export function renderDownloads(template, manifest) {
  const latest = manifest.releases.filter(item => item.version === manifest.latest);
  if (latest.length !== 1) throw new Error("Expected one latest release");
  const { tag, status, mods, desktop } = latest[0];
  const link = (item, en, ja, primary = false, header = false) => {
    const url = assetUrl(manifest.repository, tag, item.asset);
    const role = header ? ' data-role="header-mod-download"' : "";
    const label = ja ? ` data-ja="${escape(ja)}"` : "";
    return `<a class="download-link${primary ? " primary" : ""}"${role} href="${escape(url)}" title="${escape(item.asset)}" download${label}>${escape(en)}</a>`;
  };
  const preview = status === "preview";
  const fields = {
    header: link(mods[0], `PC Mod (${mods[0].gameVersion})`, null, true, true),
    badge: `data-ja="${escape(tag)}${preview ? " 先行公開" : ""}">${escape(tag)}${preview ? " Preview" : ""}`,
    mods: mods.map(mod => {
      const button = link(mod, `Download PC Mod (BS ${mod.gameVersion})`, `PC Mod をダウンロード (BS ${mod.gameVersion})`, true);
      return `<div class="mod-download">${button}<small>${escape(mod.requirements.join(" · "))}</small></div>`;
    }).join("\n          "),
    desktop: link(desktop, `Windows App (${tag})`, `Windows アプリ (${tag})`),
  };
  return template.replace(/\{\{release\.(\w+)\}\}/g, (_, field) => {
    if (!Object.hasOwn(fields, field)) throw new Error(`Unknown release field ${field}`);
    return fields[field];
  });
}
