//! Remote control for development builds (the `automation` feature), so
//! `scripts/dev/input.sh` can click, type, scroll and take screenshots without moving
//! the real mouse pointer or bringing the window to the front.
//!
//! With `TENON_AUTOMATION=<file>` set, the window listens on a loopback port and writes
//! the port number to that file. A client POSTs commands over HTTP, one per line (curl:
//! `curl --data-binary @commands http://127.0.0.1:PORT/`); they run in order and the
//! reply has one line per command, `ok` or `error: …` (status 400, and the rest is
//! skipped). Coordinates are physical pixels of the window's content, as in its
//! screenshots; the window divides them by its scale factor.
//!
//! - `move X Y [left|right|middle]`: the pointer moves there (with a button held: a drag)
//! - `down X Y BUTTON CLICKS [MODS]`, `up X Y BUTTON CLICKS [MODS]`: a button press or
//!   release; `CLICKS` is 2 for the second half of a double click, `MODS` like
//!   `ctrl-shift`
//! - `scroll X Y NOTCHES`: the wheel, positive scrolls down
//! - `leave`: the pointer leaves the window
//! - `key KEYSTROKE`: a keystroke in GPUI's syntax, e.g. `ctrl-shift-p`, `enter`
//! - `text TEXT`: types the rest of the line
//! - `wait MS`: waits, e.g. for an animation or a git command
//! - `screenshot PATH`: draws a fresh frame and saves it as a PNG (a Windows path on Windows); works
//!   while the window is covered or minimized

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseExitEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, Point, ScrollDelta, ScrollEvent,
    TouchPhase, Window, point, px,
};

type Request = (String, flume::Sender<Result<(), String>>);

static PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();

/// The port this window listens on, once it does.
pub(super) fn port() -> Option<u16> {
    PORT.get().copied()
}

/// Starts listening when `TENON_AUTOMATION` names the file for the port number.
pub(super) fn start(window: AnyWindowHandle, cx: &mut App) {
    let Some(port_file) = std::env::var_os("TENON_AUTOMATION")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    let listener = match TcpListener::bind(("127.0.0.1", 0)) {
        Ok(listener) => listener,
        Err(error) => {
            tracing::warn!("automation: cannot listen: {error}");
            return;
        }
    };
    let port = match listener.local_addr() {
        Ok(address) => address.port(),
        Err(error) => {
            tracing::warn!("automation: no local address: {error}");
            return;
        }
    };
    if let Err(error) = std::fs::write(&port_file, port.to_string()) {
        tracing::warn!("automation: cannot write {}: {error}", port_file.display());
        return;
    }
    tracing::info!("automation: listening on 127.0.0.1:{port}");
    let _ = PORT.set(port);

    let (requests, incoming) = flume::unbounded::<Request>();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let requests = requests.clone();
            std::thread::spawn(move || {
                if let Err(error) = serve(stream, &requests) {
                    tracing::warn!("automation: {error}");
                }
            });
        }
    });
    cx.spawn(async move |cx| {
        while let Ok((line, reply)) = incoming.recv_async().await {
            let pause = match line.strip_prefix("wait ") {
                Some(ms) => match ms.trim().parse() {
                    Ok(ms) => Ok(Duration::from_millis(ms)),
                    Err(_) => Err(format!("wait: not a number of milliseconds: {ms:?}")),
                },
                None => cx
                    .update_window(window, |_, window, cx| run(&line, window, cx))
                    .unwrap_or_else(|error| Err(error.to_string()))
                    // Give the window a moment to react before the next event.
                    .map(|()| Duration::from_millis(30)),
            };
            if let Ok(pause) = pause {
                cx.background_executor().timer(pause).await;
            }
            let _ = reply.send(pause.map(|_| ()));
        }
    })
    .detach();
}

/// Answers one HTTP request: its body's lines are the commands.
fn serve(stream: TcpStream, requests: &flume::Sender<Request>) -> std::io::Result<()> {
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if !line.starts_with("POST ") {
        return respond(&mut writer, 405, "error: send the commands with POST\n");
    }
    let mut length = 0;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body = String::from_utf8_lossy(&body);

    let mut answer = String::new();
    let mut status = 200;
    for command in body.lines().filter(|line| !line.trim().is_empty()) {
        let (reply, result) = flume::bounded(1);
        if requests.send((command.to_owned(), reply)).is_err() {
            return respond(&mut writer, 503, "error: the window is gone\n");
        }
        match result.recv() {
            Ok(Ok(())) => answer.push_str("ok\n"),
            Ok(Err(error)) => {
                answer.push_str(&format!("error: {command}: {error}\n"));
                status = 400;
                break;
            }
            Err(_) => return respond(&mut writer, 503, "error: the window is gone\n"),
        }
    }
    respond(&mut writer, status, &answer)
}

fn respond(writer: &mut TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        405 => "Method Not Allowed",
        _ => "Service Unavailable",
    };
    write!(
        writer,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn run(line: &str, window: &mut Window, cx: &mut App) -> Result<(), String> {
    let (command, rest) = line.trim_end().split_once(' ').unwrap_or((line.trim(), ""));
    let args: Vec<&str> = rest.split_whitespace().collect();
    let position = |window: &Window| -> Result<Point<gpui_kit::Pixels>, String> {
        let number = |ix: usize| {
            args.get(ix)
                .and_then(|value| value.parse::<f32>().ok())
                .ok_or_else(|| "expected X Y".to_owned())
        };
        let scale = window.scale_factor();
        Ok(point(px(number(0)? / scale), px(number(1)? / scale)))
    };
    let event = match command {
        "move" => PlatformInput::MouseMove(MouseMoveEvent {
            position: position(window)?,
            pressed_button: args.get(2).map(|name| button(name)).transpose()?,
            modifiers: Modifiers::default(),
        }),
        "down" | "up" => {
            let position = position(window)?;
            let button = button(args.get(2).copied().unwrap_or("left"))?;
            let click_count = args
                .get(3)
                .and_then(|count| count.parse().ok())
                .unwrap_or(1);
            let modifiers = modifiers(args.get(4).copied().unwrap_or(""))?;
            if command == "down" {
                PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                    first_mouse: false,
                })
            } else {
                PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                })
            }
        }
        "scroll" => {
            let notches: f32 = args
                .get(2)
                .and_then(|value| value.parse().ok())
                .ok_or("expected X Y NOTCHES")?;
            PlatformInput::Scroll(ScrollEvent {
                position: position(window)?,
                // Windows scrolls three lines per notch by default; up is positive.
                delta: ScrollDelta::Lines(point(0., -3. * notches)),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
                source: Default::default(),
            })
        }
        "leave" => PlatformInput::MouseExited(MouseExitEvent {
            position: point(px(-1.), px(-1.)),
            pressed_button: None,
            modifiers: Modifiers::default(),
        }),
        "key" => {
            let keystroke = Keystroke::parse_with_os(rest.trim(), cx.platform_info().os)
                .map_err(|error| error.to_string())?;
            window.dispatch_keystroke(keystroke, cx);
            return Ok(());
        }
        "text" => {
            for ch in rest.chars() {
                let key = match ch {
                    ' ' => "space".to_owned(),
                    _ => ch.to_lowercase().collect(),
                };
                window.dispatch_keystroke(
                    Keystroke {
                        modifiers: Modifiers {
                            shift: ch.is_uppercase(),
                            ..Modifiers::default()
                        },
                        key,
                        key_char: Some(ch.to_string()),
                    },
                    cx,
                );
            }
            return Ok(());
        }
        "screenshot" => return screenshot(rest.trim(), window, cx),
        _ => return Err("unknown command".to_owned()),
    };
    window.dispatch_event(event, cx);
    // Lay out what the event changed now: a covered or minimized window may get no
    // frames of its own, and the next event should hit what is there now.
    window.draw(cx).clear(cx);
    Ok(())
}

/// Saves a fresh frame of the window as a PNG.
fn screenshot(path: &str, window: &mut Window, cx: &mut App) -> Result<(), String> {
    if path.is_empty() {
        return Err("expected a path".to_owned());
    }
    window.refresh();
    window.draw(cx).clear(cx);
    let image = window
        .render_to_image()
        .map_err(|error| error.to_string())?;
    image.save(path).map_err(|error| error.to_string())
}

fn button(name: &str) -> Result<MouseButton, String> {
    match name {
        "left" => Ok(MouseButton::Left),
        "right" => Ok(MouseButton::Right),
        "middle" => Ok(MouseButton::Middle),
        _ => Err(format!("unknown button {name:?}")),
    }
}

fn modifiers(names: &str) -> Result<Modifiers, String> {
    let mut modifiers = Modifiers::default();
    for name in names.split('-').filter(|name| !name.is_empty()) {
        match name {
            "ctrl" => modifiers.control = true,
            "alt" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            "cmd" => modifiers.platform = true,
            // The platform's main modifier, as in `primary!`: Cmd on macOS, Ctrl elsewhere.
            "primary" if cfg!(target_os = "macos") => modifiers.platform = true,
            "primary" => modifiers.control = true,
            _ => return Err(format!("unknown modifier {name:?}")),
        }
    }
    Ok(modifiers)
}
