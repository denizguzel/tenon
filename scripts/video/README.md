# Demo videos and screenshots

The videos on the website and the pictures in the README and on the site are taken from a
real Tenon window, not edited by hand:

- `hero`: about 23 s, loops at the top of the page (`site/public/media/tenon-demo.*`).
- `tour`: about a minute, in the Tour section (`site/public/media/tenon-tour.*`).
- `sprites`: about 20 s, pixel art, sprite sheet Grid/Animate and `.aseprite` preview in the Previews section (`site/public/media/tenon-sprites.*`).
- `shots`: every screenshot in `docs/images/`, which the site copies when it is built.
- `gif`: `docs/images/live-refresh.gif`, five terminal commands and the window following.

```sh
scripts/video/make.sh hero          # or: tour, sprites, shots, gif
```

That runs every step below. Work files go to `/tmp/tenon-video` (`VIDEO_OUT` changes it).

## What it needs

- WSL with Windows interop, as for `scripts/dev/run-tenon.sh`. The window is given a fixed
  size (`VIDEO_SIZE`, in logical pixels), so the monitor does not matter; at 125% scaling
  the videos' window is 1920x1026 pixels, the screenshots' 1800x1066.
- `uv` (Pillow comes through `uv run --with pillow`) and `ffmpeg` with libx264 and
  libvpx-vp9.
- The Segoe UI and Consolas fonts, read from `/mnt/c/Windows/Fonts`
  (`TENON_VIDEO_FONTS` points elsewhere).
- Network access once, to clone github.com/sharkdp/bat.

## The steps

1. `demo-repos.sh [DIR]` creates the repositories the scenes play in: `bat` at a fixed
   commit (a real history; pushes go to a local copy), `lighthouse` (a made-up project
   with uncommitted changes to an image, a lockfile and a notebook, built from
   `fixtures/`, two worktrees and a branch that conflicts), `conflict` (in the middle of a
   conflicted merge) and `rebase` (a pushed branch with a fixup and a WIP commit). Every
   person in them is made up, with example.com addresses.
2. `window.sh [DIR] [THEME]` starts the recording window: the dev build with the release
   look (`TENON_DEV_RELEASE_LOOK=1`), its own settings (`settings.py`, in
   `%USERPROFILE%\.cache\tenon\video-config`) with the four repositories as tabs. It also
   starts `ai_server.py`, a stand-in for a local model server that answers every AI
   request with one fixed commit message: no model, no key, nothing sent anywhere.
3. `scenes.py hero|tour OUT` plays the scene in the window through gpui-kit's driver
   (`director.py`): every step clicks, types or drags in the real window and saves a
   screenshot, and the director writes down when each screenshot shows in the video, where
   the drawn cursor goes, the camera, captions, highlight rings and the terminal card. The
   video's clock only moves by the durations the scene gives, so how long the app or the
   driver takes does not show. (gpui-kit's driver can also record the window itself,
   `input.sh --do 'record start FILE.mp4'`, but that is a real-time capture: every git
   command's wait shows, there is no drawn cursor, camera or caption, and on Windows the
   window runs `ffmpeg` from its own `PATH`. It suits a quick look at an animation, not
   these videos.)
4. `compose.py OUT FRAMES` draws the frames at 1920x1080, 30 fps: the window on a dark
   stage, the camera's eased zooms, the cursor and its click ripples, rings, the terminal
   card, captions and the tour's end card (logo from `crates/tenon/assets/tenon.png`).
5. `encode.sh FRAMES OUT NAME [POSTER_FRAME]` makes the VP9 WebM, the H.264 MP4 and the
   poster.

`shots.py` and `live_gif.py` replace steps 3 to 5 for the pictures. On a runner, `keep_same.py`
then puts back those that only differ in how long a search took.

`make.sh NAME --check` stops after step 3; look at the screenshots in
`/tmp/tenon-video/NAME/` before spending time on frames. To try a few frames:
`uv run --with pillow python scripts/video/compose.py /tmp/tenon-video/hero /tmp/f --only 0,90,300`.

## When the window changes

Scenes name what they click by its accessible label (`role:button label:Push`), so most
layout changes need nothing but recording again. A renamed button stops the scene with the
selector it did not find; `scripts/dev/input.sh --find role:button` lists what is there.
The camera's targets and a few rings are pixels of the window's screenshot: run
`make.sh NAME --check` and compare them with the pictures. Captions say only what the
video shows; keep them honest when a scene changes.
