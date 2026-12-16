#!/usr/bin/env python3
"""Writes the tenon-kit review page: DIR/index.html from DIR/stories.tsv and DIR/shots/.

    python3 -I kit-sheet.py DIR GIT_STATE

Plain static HTML without scripts or external files; the shots are linked relatively. Every
story is listed (section, title, id), with its Light and Dark shot side by side when they
exist; a click opens the shot at full size.
"""

import html
import os
import sys
import time


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    review, state = sys.argv[1], sys.argv[2]
    sections = []
    with open(os.path.join(review, "stories.tsv"), encoding="utf-8") as file:
        for line in file:
            parts = line.rstrip("\n").split("\t")
            if len(parts) != 3:
                continue
            story_id, section, title = parts
            if not sections or sections[-1][0] != section:
                sections.append((section, []))
            sections[-1][1].append((story_id, title))

    def shot(story_id, theme):
        name = f"shots/{story_id}-{theme}.png"
        path = os.path.join(review, name)
        if not os.path.exists(path):
            return f'<div class="shot missing {theme}">no {theme} shot</div>'
        stamp = time.strftime("%H:%M:%S", time.localtime(os.path.getmtime(path)))
        link = html.escape(name, quote=True)
        return (
            f'<figure class="shot {theme}"><a href="{link}"><img src="{link}" loading="lazy" '
            f'alt="{html.escape(story_id)} {theme}"></a>'
            f"<figcaption>{theme}, {stamp}</figcaption></figure>"
        )

    total = sum(len(stories) for _, stories in sections)
    out = [
        "<!doctype html><html lang=en><meta charset=utf-8><title>Tenon Kit review</title>",
        "<style>",
        "body{font:14px system-ui,sans-serif;margin:0;background:#f4f4f5;color:#18181b}",
        "header{padding:16px 24px;background:#18181b;color:#fafafa;position:sticky;top:0;z-index:2}",
        "header h1{margin:0 0 4px;font-size:18px}header p{margin:0;opacity:.7}",
        "nav{padding:8px 24px;background:#e4e4e7;display:flex;flex-wrap:wrap;gap:4px 16px}",
        "nav a{color:#3f3f46}",
        "main{padding:0 24px 48px}",
        "h2{margin:32px 0 8px;font-size:20px;border-bottom:1px solid #d4d4d8}",
        "h2 small{font-weight:400;color:#71717a}",
        "article{margin:16px 0}",
        "h3{margin:0;font-size:15px}h3 code{font-weight:400;color:#71717a;margin-left:8px}",
        ".pair{display:grid;grid-template-columns:1fr 1fr;gap:12px;margin-top:6px}",
        ".shot{margin:0;border:1px solid #d4d4d8;border-radius:6px;overflow:hidden;background:#fff}",
        ".shot img{display:block;width:100%;height:auto}",
        ".shot figcaption{padding:2px 8px;font-size:11px;color:#71717a;background:#fafafa}",
        ".missing{padding:24px;color:#a1a1aa;text-align:center}",
        "</style>",
        "<header><h1>Tenon Kit review</h1>",
        f"<p>{time.strftime('%Y-%m-%d %H:%M:%S')} &middot; built from "
        f"{html.escape(state)} &middot; {total} stories in {len(sections)} sections</p></header>",
        "<nav>",
    ]
    for section, stories in sections:
        out.append(
            f'<a href="#{html.escape(section, quote=True)}">'
            f"{html.escape(section)} ({len(stories)})</a>"
        )
    out.append("</nav><main>")
    for section, stories in sections:
        out.append(
            f'<h2 id="{html.escape(section, quote=True)}">{html.escape(section)} '
            f"<small>{len(stories)} stories</small></h2>"
        )
        for story_id, title in stories:
            out.append(
                f'<article id="{html.escape(story_id, quote=True)}">'
                f"<h3>{html.escape(title)}<code>{html.escape(story_id)}</code></h3>"
                f'<div class="pair">{shot(story_id, "light")}{shot(story_id, "dark")}</div>'
                "</article>"
            )
    out.append("</main></html>")
    with open(os.path.join(review, "index.html"), "w", encoding="utf-8") as file:
        file.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
