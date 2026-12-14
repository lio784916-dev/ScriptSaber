import { readFile } from "node:fs/promises";

const manifest = JSON.parse(await readFile(new URL("../releases.json", import.meta.url), "utf8"));
const latest = manifest.releases.find(item => item.version === manifest.latest);
const expectedUrl = (release, asset) =>
  `https://github.com/${manifest.repository}/releases/download/${release.tag}/${asset}`;

export async function checkDownloads(page, check, prefix, language) {
  const observed = await page.evaluate(prefix => {
    const links = selector => Array.from(document.querySelectorAll(selector), a => ({
      url: a.href, download: a.hasAttribute("download"), label: a.textContent,
      requirements: a.parentElement.querySelector("small")?.textContent,
    }));
    return {
      mods: links(`#${prefix}-mod-downloads a`), desktop: links(`#${prefix}-desktop-downloads a`),
      badge: document.querySelector(".version-badge").textContent,
      instructions: Array.from(document.querySelectorAll("p")).find(p => p.textContent.includes("BSManager"))?.textContent,
      header: links('[data-role="header-mod-download"]'),
    };
  }, prefix);
  const ja = language === "ja";
  const same = (link, item) => link?.download && link.url === expectedUrl(latest, item.asset);
  check(`downloads-${prefix}-${language}`, observed,
    observed.mods.length === latest.mods.length && latest.mods.every((mod, index) => {
      const link = observed.mods[index];
      return same(link, mod) && link.label.includes(mod.gameVersion) && link.label.includes(ja ? "ダウンロード" : "Download")
        && link.requirements === mod.requirements.join(" · ");
    }) && observed.badge.startsWith(latest.tag)
    && observed.desktop.length === 1 && same(observed.desktop[0], latest.desktop)
    && observed.desktop[0].label.includes(latest.tag)
    && (prefix !== "inline" || same(observed.header[0], latest.mods[0]))
    && /BSIPA.*BSML.*BSManager/.test(observed.instructions));
}

export async function checkStaticDownloads(browser, url, check) {
  const page = await browser.newPage({ javaScriptEnabled: false });
  try {
    for (const [prefix, path] of [["inline", ""], ["guide", "guide.html"]]) {
      await page.goto(url + path);
      await checkDownloads(page, check, prefix, "static");
    }
  } finally {
    await page.close();
  }
}

export async function checkHistory(page, check) {
  await page.locator("#release-list article").first().waitFor({ state: "attached", timeout: 6000 });
  const actual = await page.locator("#release-list article").evaluateAll(cards =>
    cards.map(card => Array.from(card.querySelectorAll("a[download]"), link => link.href)));
  const expected = manifest.releases.map(item => [...item.mods, ...item.desktop ? [item.desktop] : []]
    .map(file => expectedUrl(item, file.asset)));
  check("release-history-links", actual, JSON.stringify(actual) === JSON.stringify(expected));
}
