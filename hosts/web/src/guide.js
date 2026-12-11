import { assetUrl, getLatestRelease, loadReleases } from "./releases.js";

const languageButton = document.querySelector('[data-action="language"]');
const versionBadge = document.getElementById("guide-version-badge");
const modDownloads = document.getElementById("guide-mod-downloads");
const desktopDownloads = document.getElementById("guide-desktop-downloads");
const releaseList = document.getElementById("release-list");

const translations = Array.from(document.querySelectorAll("[data-ja]"), element => ({
  element, en: element.textContent, ja: element.dataset.ja,
}));

const STORAGE_KEY = "scriptsaber.pageLang";
let manifest = null;

function initialLanguage() {
  try {
    const saved = sessionStorage.getItem(STORAGE_KEY);
    if (saved === "ja" || saved === "en") return saved;
  } catch {
    // Ignore storage restrictions.
  }
  return /^ja(?:-|$)/i.test(navigator.language) ? "ja" : "en";
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function makeButton(url, label, filename, primary) {
  const link = el("a", primary ? "download-link primary" : "download-link", label);
  link.href = url;
  link.title = filename;
  link.setAttribute("download", "");
  return link;
}

function renderReleases(language) {
  const latest = getLatestRelease(manifest);
  if (!latest) return;
  const isJa = language === "ja";

  if (versionBadge) {
    versionBadge.textContent = latest.status === "preview"
      ? (isJa ? `v${latest.version} 先行公開` : `v${latest.version} Preview`)
      : `v${latest.version}`;
  }

  modDownloads.replaceChildren();
  for (const mod of latest.mods) {
    modDownloads.append(makeButton(
      assetUrl(manifest.repository, latest.tag, mod.asset),
      isJa ? `PC Mod をダウンロード (BS ${mod.gameVersion})` : `Download PC Mod (BS ${mod.gameVersion})`,
      mod.asset,
      true,
    ));
  }

  desktopDownloads.replaceChildren();
  if (latest.desktop) {
    desktopDownloads.append(makeButton(
      assetUrl(manifest.repository, latest.tag, latest.desktop.asset),
      isJa ? `Windows アプリ (v${latest.version})` : `Windows App (v${latest.version})`,
      latest.desktop.asset,
      false,
    ));
  }

  releaseList.replaceChildren();
  for (const release of manifest.releases) {
    const card = el("article", "release-item");
    const head = el("div", "release-item-head");
    head.append(el("h3", "release-item-title", `v${release.version}`));
    if (release.status === "preview") {
      head.append(el("span", "version-badge subtle", isJa ? "先行公開" : "Preview"));
    }
    card.append(head);

    const notes = release.notes?.[isJa ? "ja" : "en"] ?? [];
    if (notes.length > 0) {
      const list = el("ul", "release-notes");
      for (const line of notes) list.append(el("li", "", line));
      card.append(list);
    }

    const actions = el("div", "release-actions");
    for (const mod of release.mods) {
      actions.append(makeButton(
        assetUrl(manifest.repository, release.tag, mod.asset),
        `PC Mod (BS ${mod.gameVersion})`,
        mod.asset,
        false,
      ));
    }
    if (release.desktop) {
      actions.append(makeButton(
        assetUrl(manifest.repository, release.tag, release.desktop.asset),
        isJa ? "Windows アプリ" : "Windows App",
        release.desktop.asset,
        false,
      ));
    }
    card.append(actions);
    releaseList.append(card);
  }
}

function setLanguage(language, persist = false) {
  document.documentElement.lang = language;
  document.title = language === "ja" ? "ScriptSaber — 導入・使い方" : "ScriptSaber — Install & Guide";
  for (const { element, en, ja } of translations) {
    element.textContent = language === "ja" ? ja : en;
  }
  languageButton.setAttribute("aria-label", language === "ja" ? "英語に切り替え" : "Switch to Japanese");
  if (persist) {
    try {
      sessionStorage.setItem(STORAGE_KEY, language);
    } catch {
      // Ignore storage restrictions.
    }
  }
  renderReleases(language);
}

setLanguage(initialLanguage());
languageButton.addEventListener("click", () => {
  setLanguage(document.documentElement.lang === "ja" ? "en" : "ja", true);
});

loadReleases().then(data => {
  manifest = data;
  renderReleases(document.documentElement.lang);
}).catch(() => {});
