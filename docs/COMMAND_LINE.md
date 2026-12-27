# Command line

Made for coding agents and scripts. A window that is already open does what is asked right
away; otherwise the first two commands below start one.

| Command | What it does |
|---|---|
| `tenon REPO` | Opens the repository, or switches to its tab. |
| `tenon [REPO] --commit REVISION`, `tenon [REPO] --diff FROM[..TO]` | Shows a commit or a range of changes. |
| `tenon tabs` | Lists the open repositories; `*` marks the active one. |
| `tenon group add NAME REPO... [--color COLOR]` | Puts repositories in a tab group. Opens those that are not open and creates the group if needed. |
| `tenon group remove REPO...` | Takes repositories out of their group. Their tabs stay open. |
| `tenon group rename NAME NEW_NAME` | Renames a group. |
| `tenon group color NAME COLOR` | Changes a group's color; `none` takes it away. |
| `tenon group collapse NAME`, `tenon group expand NAME` | Hides or shows a group's tabs. |
| `tenon close REPO...` | Closes tabs. The repositories keep their group. |

Colors: `red`, `orange`, `yellow`, `green`, `blue`, `purple`.

`tabs`, `group` and `close` never bring the window to the front or switch to another tab
(unless the active one is closed or hidden). Without an open window they change the saved
tabs, which the next window starts with. A command that fails changes nothing.

A repository in a folder called `tabs`, `group` or `close` opens as `tenon ./tabs`.

## JSON

With `--json`, `tabs`, `group` and `close` print the tabs and groups as they are afterwards:

```json
{
  "running": true,
  "tabs": [
    {
      "path": "/home/me/api",
      "name": null,
      "group": "work",
      "color": null,
      "active": true,
      "pinned": false
    }
  ],
  "groups": [
    {
      "name": "work",
      "color": "red",
      "collapsed": false,
      "repos": ["/home/me/api"]
    }
  ]
}
```

`running` is `false` when no window is open. A pinned tab is shown outside its group.

Exit codes: `0` done, `1` failed (the reason is on standard error), `2` the command line was
not understood.

## Windows and WSL

`tenon.exe` is in `%LOCALAPPDATA%\Programs\Tenon`. It is a window program: a terminal does
not wait for it or show its output unless the output is piped (`tenon tabs | more`), which is
what agents and scripts do anyway.

From a folder inside WSL, relative and absolute Linux paths work as they are:

```sh
/mnt/c/Users/me/AppData/Local/Programs/Tenon/tenon.exe group add work ~/api ~/web
```

From a folder on the Windows disk, pass `"$(wslpath -w ~/api)"`, or list `WSL_DISTRO_NAME`
in `WSLENV`.
