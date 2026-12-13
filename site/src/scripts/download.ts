// Points the Download buttons at the file for the visitor's system, from the latest
// release on GitHub. If GitHub cannot be reached they keep leading to the release page.
const platform = (
  (navigator as Navigator & { userAgentData?: { platform: string } }).userAgentData?.platform ||
  navigator.platform ||
  navigator.userAgent
).toLowerCase();
// Android reports itself as Linux; there is nothing to download for it.
const system = platform.includes("mac")
  ? "macos"
  : platform.includes("win")
    ? "windows"
    : platform.includes("linux") && !/android/i.test(navigator.userAgent)
      ? "linux"
      : null;
const labels = { macos: "Download for macOS", windows: "Download for Windows", linux: "Download for Linux" };
const files = {
  macos: /-macos-universal\.dmg$/,
  windows: /-windows-x64-setup\.exe$/,
  linux: /-linux-x64\.tar\.gz$/,
};
const buttons = document.querySelectorAll<HTMLAnchorElement>("[data-download], [data-download-small]");
if (system) {
  document.querySelectorAll<HTMLElement>("[data-download-label]").forEach((label) => {
    label.textContent = labels[system];
  });
  document.querySelectorAll<HTMLElement>("[data-download-icon]").forEach((icon) => {
    icon.hidden = icon.dataset.downloadIcon !== system;
  });
}
fetch("https://api.github.com/repos/denizguzel/tenon/releases/latest")
  .then((response) => (response.ok ? response.json() : null))
  .then((release) => {
    if (!release) return;
    const version = release.tag_name.replace(/^v/, "");
    const wanted = system && files[system];
    const file = wanted && release.assets.find((a: { name: string }) => wanted.test(a.name));
    if (file) buttons.forEach((button) => (button.href = file.browser_download_url));
    const pill = document.getElementById("release-pill") as HTMLAnchorElement | null;
    const pillText = document.getElementById("release-text");
    if (pill && pillText) {
      pill.href = release.html_url;
      pillText.textContent = `Version ${version} is out`;
    }
    const note = document.getElementById("version-note");
    if (!note) return;
    note.textContent = `Version ${version} · `;
    const link = document.createElement("a");
    link.href = release.html_url;
    link.className = "text-link hover:underline";
    link.textContent = "What's new";
    note.append(link);
  })
  .catch(() => {});
