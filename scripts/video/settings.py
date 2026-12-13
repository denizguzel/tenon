"""Writes the settings of the recording window: the demo repositories as tabs.

    python3 settings.py OUT.json DISTRO REPOS_DIR THEME
"""
import json
import sys

out, distro, repos, theme = sys.argv[1:5]
tabs = [f"\\\\wsl.localhost\\{distro}" + f"{repos}/{name}".replace("/", "\\")
        for name in ("bat", "lighthouse", "conflict", "rebase")]
settings = {"theme": theme, "open_tabs": tabs, "active_tab": 0, "recent": tabs, "zoom": 1.0}
with open(out, "w") as f:
    json.dump(settings, f, indent=2)
