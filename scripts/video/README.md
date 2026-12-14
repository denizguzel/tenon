# Demo videos

The two videos on the website are recorded from a real Tenon window, not edited by hand:

- `hero`: about 22 s, loops at the top of the page (`site/public/media/tenon-demo.*`).
- `tour`: about a minute, in the Tour section (`site/public/media/tenon-tour.*`).

```sh
scripts/video/make.sh hero          # or: tour
```

That runs every step below and writes the `.webm`, `.mp4` and `-poster.jpg` files into
`site/public/media/`. Work files go to `/tmp/tenon-video` (`VIDEO_OUT` changes it).

## What it needs

- WSL with Windows interop, as for `scripts/dev/run-tenon.sh`, and a second monitor
  where the window is maximized to a 2560x1380 client area (2560x1440 with the taskbar).
  The scenes click at fixed pixels of that window.
- `uv` (Pillow comes through `uv run --with pillow`) and `ffmpeg` with libx264 and
  libvpx-vp9.
- The Segoe UI and Consolas fonts, read from `/mnt/c/Windows/Fonts`
  (`TENON_VIDEO_FONTS` points elsewhere).
- Network access once, to clone github.com/sharkdp/bat.

## The steps

1. `demo-repos.sh [DIR]` creates the repositories the scenes play in: `bat` at a fixed
   commit (a real history; pushes go to a local copy), `lighthouse` (a made-up project
   with uncommitted changes to an image, a lockfile and a notebook, built from
   `fixtures/`), `conflict` (in the middle of a conflicted merge) and `rebase` (a branch
   with a fixup and a WIP commit). Every person in them is made up, with example.com
   addresses.
2. `window.sh [DIR] [THEME]` starts the recording window: the dev build with the release
   look (`TENON_DEV_RELEASE_LOOK=1`), its own settings (`settings.py`, in
   `%USERPROFILE%\.cache\tenon\video-config`) with the four repositories as tabs.
3. `scenes.py hero|tour OUT` plays the scene in the window through
   `scripts/dev/input.sh` (`director.py`): every step clicks, types or drags in the real
   window and saves a screenshot, and the director writes down when each screenshot
   shows in the video, where the drawn cursor goes, the camera, captions, highlight rings
   and the terminal card. The video's clock only moves by the durations the scene gives,
   so how long the app or the driver takes does not show. (gpui-kit's driver can also
   record the window itself, `input.sh --do 'record start FILE.mp4'`, but that is a
   real-time capture: every git command's wait shows, there is no drawn cursor, camera or
   caption, and on Windows the window runs `ffmpeg` from its own `PATH`. It suits a quick
   look at an animation, not these videos.)
4. `compose.py OUT FRAMES` draws the frames at 1920x1080, 30 fps: the window on a dark
   stage, the camera's eased zooms, the cursor and its click ripples, rings, the terminal
   card, captions and the tour's end card (logo from `site/public/tenon.png`).
5. `encode.sh FRAMES OUT NAME [POSTER_FRAME]` makes the VP9 WebM, the H.264 MP4 and the
   poster.

`make.sh NAME --check` stops after step 3; look at the screenshots in
`/tmp/tenon-video/NAME/` before spending time on frames. To try a few frames:
`uv run --with pillow python scripts/video/compose.py /tmp/tenon-video/hero /tmp/f --only 0,90,300`.

## When the window changes

The coordinates at the top of `scenes.py` and in its steps are pixels of the window's
screenshot. After a layout change, run `make.sh NAME --check`, see which screenshot went
wrong, take the new position from a screenshot (`scripts/dev/input.sh --out`), and
record again. Captions say only what the video shows; keep them honest when a scene
changes.
