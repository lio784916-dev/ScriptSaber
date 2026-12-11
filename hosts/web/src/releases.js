export function assetUrl(repository, tag, asset) {
  return `https://github.com/${repository}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(asset)}`;
}

export function getLatestRelease(manifest) {
  if (!manifest || !Array.isArray(manifest.releases) || manifest.releases.length === 0) return null;
  return manifest.releases.find(item => item.version === manifest.latest) ?? manifest.releases[0];
}

export async function loadReleases() {
  const response = await fetch(new URL("../releases.json", import.meta.url));
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  return response.json();
}
