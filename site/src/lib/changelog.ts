// Reads the repository's CHANGELOG.md (the same text a release's notes and the app's
// update dialog show) into releases for the Changelog page, at build time.
import source from "../../../CHANGELOG.md?raw";

export interface Block {
  /** A paragraph, or a list of items. */
  kind: "text" | "list";
  /** One HTML string for a paragraph, one per item for a list. */
  items: string[];
}

export interface Group {
  /** "New", "Changes", "Fixes"…; empty for text right under the version. */
  title: string;
  blocks: Block[];
}

export interface Release {
  version: string;
  date: string;
  groups: Group[];
}

const escape = (text: string) =>
  text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** The inline Markdown the changelog uses: code, bold and links. */
function inline(text: string): string {
  return escape(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/\[([^\]]+)\]\((https?:[^)\s]+)\)/g, '<a href="$2">$1</a>');
}

export function releases(): Release[] {
  const found: Release[] = [];
  let group: Group | undefined;
  let block: Block | undefined;
  for (const line of source.split(/\r?\n/)) {
    const version = /^## (\S+) — (\S+)/.exec(line);
    if (version) {
      group = { title: "", blocks: [] };
      found.push({ version: version[1], date: version[2], groups: [group] });
      block = undefined;
      continue;
    }
    const release = found.at(-1);
    // The file's own introduction, before the first release.
    if (!release || !group) continue;
    const heading = /^### (.+)/.exec(line);
    if (heading) {
      group = { title: heading[1], blocks: [] };
      release.groups.push(group);
      block = undefined;
    } else if (line.trim() === "") {
      if (block?.kind === "text") block = undefined;
    } else if (line.startsWith("- ")) {
      if (block?.kind !== "list") {
        block = { kind: "list", items: [] };
        group.blocks.push(block);
      }
      block.items.push(line.slice(2));
    } else if (block && (block.kind === "text" || /^\s/.test(line))) {
      // A wrapped line of the paragraph or list item above.
      block.items[block.items.length - 1] += ` ${line.trim()}`;
    } else {
      block = { kind: "text", items: [line.trim()] };
      group.blocks.push(block);
    }
  }
  for (const release of found) {
    release.groups = release.groups.filter((group) => group.blocks.length > 0);
    for (const group of release.groups)
      for (const block of group.blocks) block.items = block.items.map(inline);
  }
  return found;
}
