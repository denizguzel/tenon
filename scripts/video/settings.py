"""Writes the settings of the recording window: the demo repositories as tabs, and AI
commit messages answered by ai_server.py.

    python3 settings.py OUT.json DISTRO REPOS_DIR THEME
"""
import json
import sys

import ai_server

out, distro, repos, theme = sys.argv[1:5]
tabs = [f"\\\\wsl.localhost\\{distro}" + f"{repos}/{name}".replace("/", "\\")
        for name in ("bat", "lighthouse", "conflict", "rebase")]
server = f"localhost:{ai_server.PORT}"
settings = {
    "theme": theme,
    "open_tabs": tabs,
    "active_tab": 0,
    "recent": tabs,
    "zoom": 1.0,
    "welcomed": True,
    # An automatic fetch would replace bat's pinned origin/master.
    "auto_fetch_minutes": 0,
    "ai": {
        "enabled": True,
        "provider": "open-ai-compatible",
        "base_url": f"http://{server}/v1",
        "models": {"open-ai-compatible": ai_server.MODEL},
        "consented": [f"openai:{server}"],
    },
}
with open(out, "w") as f:
    json.dump(settings, f, indent=2)
