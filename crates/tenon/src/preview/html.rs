//! The HTML blocks READMEs use for their header: a centered logo, a row of badges, a
//! screenshot that follows the theme. The Markdown renderer puts every picture of such a
//! block on a line of its own and ignores the block's `align`, so blocks with pictures
//! are read here and drawn by the preview itself. Anything beyond paragraphs of text,
//! links and pictures is left to the renderer.

/// How a block lines up its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// A size given in an attribute: pixels (`96`, `96px`) or a share of the line (`50%`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Length {
    Pixels(f32),
    Percent(f32),
}

/// A picture: an `<img>`, or a `<picture>` with versions for light and dark themes.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Picture {
    pub(crate) src: String,
    /// The version for a light theme, from `<source media="(prefers-color-scheme: light)">`.
    pub(crate) light: Option<String>,
    /// The version for a dark theme.
    pub(crate) dark: Option<String>,
    pub(crate) alt: String,
    pub(crate) width: Option<Length>,
    pub(crate) height: Option<Length>,
    /// Where clicking it leads, when it is inside a link.
    pub(crate) link: Option<String>,
}

impl Picture {
    /// The address to show in a dark or light theme.
    pub(crate) fn src_for(&self, dark: bool) -> &str {
        let themed = if dark { &self.dark } else { &self.light };
        themed.as_deref().unwrap_or(&self.src)
    }
}

/// A piece of a line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        link: Option<String>,
    },
    Picture(Picture),
    Break,
}

/// One line-wrapping block, such as a `<p align="center">`.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Block {
    pub(crate) align: Align,
    /// `1` to `6` for a heading.
    pub(crate) heading: Option<u8>,
    pub(crate) content: Vec<Inline>,
}

/// The blocks of `html`, an HTML block of a Markdown document, when it has pictures and
/// nothing this module does not know.
pub(crate) fn blocks_with_pictures(html: &str) -> Option<Vec<Block>> {
    let tokens = tokenize(html)?;
    let mut reader = Reader::default();
    for token in tokens {
        reader.take(token)?;
    }
    if !reader.open.is_empty() {
        // A `<div>` closed by a later HTML block: the renderer pairs those itself.
        return None;
    }
    reader.finish_block();
    let has_picture = reader.blocks.iter().any(|block| {
        block
            .content
            .iter()
            .any(|i| matches!(i, Inline::Picture(_)))
    });
    has_picture.then_some(reader.blocks)
}

#[derive(Debug, PartialEq)]
enum Token {
    Open {
        name: String,
        attrs: Vec<(String, String)>,
    },
    Close(String),
    Text(String),
}

/// Splits `html` into tags and text, without comments. `None` when a tag is not closed.
fn tokenize(html: &str) -> Option<Vec<Token>> {
    let mut tokens = vec![];
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(comment) = rest.strip_prefix("<!--") {
            let end = comment.find("-->")?;
            rest = &comment[end + 3..];
            continue;
        }
        let starts_tag = rest.starts_with('<')
            && rest[1..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '/');
        if !starts_tag {
            let first = rest.chars().next().map_or(1, char::len_utf8);
            let end = rest[first..].find('<').map_or(rest.len(), |at| at + first);
            tokens.push(Token::Text(decode_entities(&rest[..end])));
            rest = &rest[end..];
            continue;
        }
        let (token, after) = tag(rest)?;
        tokens.push(token);
        rest = after;
    }
    Some(tokens)
}

/// The tag at the start of `text` (which starts with `<`), and the text after it.
fn tag(text: &str) -> Option<(Token, &str)> {
    let mut rest = &text[1..];
    let closing = rest.starts_with('/');
    if closing {
        rest = &rest[1..];
    }
    let name_end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(rest.len());
    let name = rest[..name_end].to_ascii_lowercase();
    rest = &rest[name_end..];
    let mut attrs = vec![];
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("/>") {
            rest = after;
            break;
        }
        if let Some(after) = rest.strip_prefix('>') {
            rest = after;
            break;
        }
        let key_end = rest.find(|c: char| c.is_whitespace() || "=>/".contains(c))?;
        if key_end == 0 {
            // A stray `/` or `=`.
            rest = &rest[1..];
            continue;
        }
        let key = rest[..key_end].to_ascii_lowercase();
        rest = rest[key_end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            rest = after.trim_start();
            let (raw, after) = match rest.chars().next()? {
                quote @ ('"' | '\'') => {
                    let end = rest[1..].find(quote)? + 1;
                    (&rest[1..end], &rest[end + 1..])
                }
                _ => {
                    let end = rest
                        .find(|c: char| c.is_whitespace() || c == '>')
                        .unwrap_or(rest.len());
                    (&rest[..end], &rest[end..])
                }
            };
            value = decode_entities(raw);
            rest = after;
        }
        attrs.push((key, value));
    }
    let token = if closing {
        Token::Close(name)
    } else {
        Token::Open { name, attrs }
    };
    Some((token, rest))
}

/// `text` with character references (`&amp;`, `&#183;`, `&#xB7;`) replaced.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest[1..]
            .find(';')
            .filter(|&end| end <= 10)
            .and_then(|end| {
                let name = &rest[1..end + 1];
                let c = match name {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => '\u{a0}',
                    "middot" => '·',
                    "copy" => '©',
                    "reg" => '®',
                    "trade" => '™',
                    "mdash" => '—',
                    "ndash" => '–',
                    "hellip" => '…',
                    "bull" => '•',
                    "rarr" => '→',
                    _ => {
                        let number = name.strip_prefix('#')?;
                        let code = match number.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => number.parse().ok()?,
                        };
                        char::from_u32(code)?
                    }
                };
                Some((c, end + 2))
            });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

const BLOCKS: [&str; 9] = ["p", "div", "center", "h1", "h2", "h3", "h4", "h5", "h6"];

/// Builds blocks from tokens.
#[derive(Default)]
struct Reader {
    blocks: Vec<Block>,
    /// The block being filled.
    current: Block,
    /// The open elements, innermost last.
    open: Vec<Open>,
    /// The `<picture>` being read.
    picture: Option<Picture>,
}

struct Open {
    name: String,
    /// The alignment of a block element.
    align: Option<Align>,
    /// The address of a link.
    link: Option<String>,
}

impl Reader {
    fn take(&mut self, token: Token) -> Option<()> {
        match token {
            Token::Text(text) => {
                if self.picture.is_some() {
                    // Whitespace between `<source>` and `<img>`.
                    return text.trim().is_empty().then_some(());
                }
                if self.open.is_empty() && !text.trim().is_empty() {
                    // Text outside a block: not a block this module draws.
                    return None;
                }
                self.text(&text);
            }
            Token::Open { name, attrs } => self.open_tag(name, &attrs)?,
            Token::Close(name) => self.close_tag(&name)?,
        }
        Some(())
    }

    fn open_tag(&mut self, name: String, attrs: &[(String, String)]) -> Option<()> {
        let attr = |key: &str| {
            attrs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, value)| value.as_str())
        };
        match name.as_str() {
            "br" => self.current.content.push(Inline::Break),
            "img" => {
                if self.open.is_empty() {
                    return None;
                }
                let mut picture = self.picture.take().unwrap_or_default();
                picture.src = attr("src")?.to_owned();
                picture.alt = attr("alt").unwrap_or_default().to_owned();
                picture.width = attr("width").and_then(length);
                picture.height = attr("height").and_then(length);
                picture.link = self.link();
                self.current.content.push(Inline::Picture(picture));
            }
            "picture" => self.picture = Some(Picture::default()),
            "source" => {
                let picture = self.picture.as_mut()?;
                let media = attr("media").unwrap_or_default().replace(' ', "");
                // The first address of a `srcset` (`a.png 1x, b.png 2x`).
                let src = attr("srcset")?.split([',', ' ']).next()?.to_owned();
                if media.contains("prefers-color-scheme:light") {
                    picture.light = Some(src);
                } else if media.contains("prefers-color-scheme:dark") {
                    picture.dark = Some(src);
                }
            }
            "a" | "b" | "strong" | "i" | "em" | "span" | "sup" | "sub" | "small" => {
                if self.open.is_empty() {
                    return None;
                }
                self.open.push(Open {
                    link: (name == "a").then(|| attr("href").unwrap_or_default().to_owned()),
                    name,
                    align: None,
                });
            }
            block if BLOCKS.contains(&block) => {
                // Blocks inside a link or `<b>` are not something to guess about.
                if self
                    .open
                    .iter()
                    .any(|open| !BLOCKS.contains(&open.name.as_str()))
                {
                    return None;
                }
                self.finish_block();
                let align = match attr("align").map(str::to_ascii_lowercase).as_deref() {
                    Some("center") => Some(Align::Center),
                    Some("right") => Some(Align::Right),
                    Some("left") => Some(Align::Left),
                    _ if block == "center" => Some(Align::Center),
                    _ => None,
                };
                self.open.push(Open {
                    name,
                    align,
                    link: None,
                });
                self.start_block();
            }
            _ => return None,
        }
        Some(())
    }

    fn close_tag(&mut self, name: &str) -> Option<()> {
        match name {
            "br" | "img" | "source" => {}
            "picture" => {
                // A `<picture>` without an `<img>` shows nothing.
                self.picture = None;
            }
            _ => {
                // Close up to the matching element; HTML forgives missing end tags.
                let at = self.open.iter().rposition(|open| open.name == name)?;
                let block = BLOCKS.contains(&name);
                if block {
                    self.finish_block();
                }
                self.open.truncate(at);
                if block {
                    self.start_block();
                }
            }
        }
        Some(())
    }

    /// Starts a block with the alignment and heading of the open blocks.
    fn start_block(&mut self) {
        let align = self
            .open
            .iter()
            .rev()
            .find_map(|open| open.align)
            .unwrap_or_default();
        let heading = self.open.iter().rev().find_map(|open| {
            let level = open.name.strip_prefix('h')?;
            level.parse().ok()
        });
        self.current = Block {
            align,
            heading,
            content: vec![],
        };
    }

    /// Ends the current block, keeping it when it shows anything.
    fn finish_block(&mut self) {
        let mut block = std::mem::take(&mut self.current);
        trim(&mut block.content);
        if !block.content.is_empty() {
            self.blocks.push(block);
        }
    }

    fn link(&self) -> Option<String> {
        self.open.iter().rev().find_map(|open| open.link.clone())
    }

    /// Adds text with HTML's white space rules: runs of white space are one space.
    fn text(&mut self, text: &str) {
        let mut collapsed = String::with_capacity(text.len());
        for c in text.chars() {
            if c.is_ascii_whitespace() {
                if !collapsed.ends_with(' ') {
                    collapsed.push(' ');
                }
            } else {
                collapsed.push(c);
            }
        }
        if collapsed.is_empty() {
            return;
        }
        let bold = self
            .open
            .iter()
            .any(|open| matches!(open.name.as_str(), "b" | "strong"));
        let italic = self
            .open
            .iter()
            .any(|open| matches!(open.name.as_str(), "i" | "em"));
        let link = self.link();
        let content = &mut self.current.content;
        // A space after a space or at a line's start is not drawn.
        let after_space = match content.last() {
            None | Some(Inline::Break) => true,
            Some(Inline::Text { text, .. }) => text.ends_with(' '),
            Some(Inline::Picture(_)) => false,
        };
        if after_space {
            collapsed = collapsed.trim_start_matches(' ').to_owned();
            if collapsed.is_empty() {
                return;
            }
        }
        match content.last_mut() {
            Some(Inline::Text {
                text,
                bold: b,
                italic: i,
                link: l,
            }) if *b == bold && *i == italic && *l == link => text.push_str(&collapsed),
            _ => content.push(Inline::Text {
                text: collapsed,
                bold,
                italic,
                link,
            }),
        }
    }
}

/// Drops white space at the ends of the lines of `content`.
fn trim(content: &mut Vec<Inline>) {
    let mut i = 0;
    while i < content.len() {
        let line_end = matches!(content.get(i + 1), None | Some(Inline::Break));
        let line_start = i == 0 || matches!(content.get(i - 1), Some(Inline::Break));
        if let Inline::Text { text, .. } = &mut content[i] {
            if line_end {
                text.truncate(text.trim_end_matches(' ').len());
            }
            if line_start {
                *text = text.trim_start_matches(' ').to_owned();
            }
            if text.is_empty() {
                content.remove(i);
                continue;
            }
        }
        i += 1;
    }
    while matches!(content.last(), Some(Inline::Break)) {
        content.pop();
    }
}

fn length(value: &str) -> Option<Length> {
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        return percent
            .trim()
            .parse()
            .ok()
            .filter(|p: &f32| *p > 0.)
            .map(Length::Percent);
    }
    value
        .trim_end_matches("px")
        .trim()
        .parse()
        .ok()
        .filter(|p: &f32| *p > 0.)
        .map(Length::Pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Inline {
        Inline::Text {
            text: text.into(),
            bold: false,
            italic: false,
            link: None,
        }
    }

    fn picture(src: &str) -> Picture {
        Picture {
            src: src.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_centered_logo() {
        let blocks = blocks_with_pictures(
            r#"<p align="center"><img src="logo.png" alt="Logo" width="96"></p>"#,
        )
        .unwrap();
        assert_eq!(
            blocks,
            vec![Block {
                align: Align::Center,
                heading: None,
                content: vec![Inline::Picture(Picture {
                    alt: "Logo".into(),
                    width: Some(Length::Pixels(96.)),
                    ..picture("logo.png")
                })],
            }]
        );
    }

    #[test]
    fn badges_share_a_line_with_spaces_between() {
        let html = r#"<p align="center">
  <a href="https://example.com/releases"><img src="https://img.shields.io/a.svg" alt="A"></a>
  <img src='b.svg' alt=B>
</p>"#;
        let blocks = blocks_with_pictures(html).unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(
            blocks[0].content,
            vec![
                Inline::Picture(Picture {
                    alt: "A".into(),
                    link: Some("https://example.com/releases".into()),
                    ..picture("https://img.shields.io/a.svg")
                }),
                text(" "),
                Inline::Picture(Picture {
                    alt: "B".into(),
                    ..picture("b.svg")
                }),
            ]
        );
    }

    #[test]
    fn a_picture_with_a_version_per_theme() {
        let html = r#"<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="light.png">
    <img src="dark.png" alt="Shot" width="50%">
  </picture>
</p>"#;
        let blocks = blocks_with_pictures(html).unwrap();
        let [Inline::Picture(shot)] = blocks[0].content.as_slice() else {
            panic!("{blocks:?}");
        };
        assert_eq!(shot.src_for(true), "dark.png");
        assert_eq!(shot.src_for(false), "light.png");
        assert_eq!(shot.width, Some(Length::Percent(50.)));
    }

    #[test]
    fn text_links_entities_and_breaks() {
        let html = r#"<div align="right"><b>Bold</b> &amp; <a href="x">link</a> &middot;<br>
  next line </div>"#;
        let mut html = html.to_owned();
        html.insert_str(html.len() - 6, r#"<img src="i.png">"#);
        let blocks = blocks_with_pictures(&html).unwrap();
        assert_eq!(blocks[0].align, Align::Right);
        assert_eq!(
            blocks[0].content,
            vec![
                Inline::Text {
                    text: "Bold".into(),
                    bold: true,
                    italic: false,
                    link: None
                },
                text(" & "),
                Inline::Text {
                    text: "link".into(),
                    bold: false,
                    italic: false,
                    link: Some("x".into())
                },
                text(" ·"),
                Inline::Break,
                text("next line "),
                Inline::Picture(picture("i.png")),
            ]
        );
    }

    #[test]
    fn nested_blocks_inherit_the_alignment() {
        let html =
            r#"<div align="center"><!-- logo --><h1><img src="a.png"> Name</h1><p>Text</p></div>"#;
        let blocks = blocks_with_pictures(html).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].heading, Some(1));
        assert_eq!(blocks[0].align, Align::Center);
        assert_eq!(blocks[1].content, vec![text("Text")]);
        assert_eq!(blocks[1].align, Align::Center);
    }

    #[test]
    fn left_to_the_renderer() {
        // No pictures.
        assert_eq!(
            blocks_with_pictures(r#"<p align="center"><b>Hi</b></p>"#),
            None
        );
        // Elements this module does not draw.
        assert_eq!(
            blocks_with_pictures(r#"<table><tr><td><img src="a.png"></td></tr></table>"#),
            None
        );
        assert_eq!(
            blocks_with_pictures(r#"<details><summary>S</summary><img src="a.png"></details>"#),
            None
        );
        // A `<div>` a later block closes.
        assert_eq!(
            blocks_with_pictures(r#"<div align="center"><img src="a.png">"#),
            None
        );
        // A bare picture with no block around it.
        assert_eq!(blocks_with_pictures(r#"<img src="a.png">"#), None);
        // A tag that never ends.
        assert_eq!(blocks_with_pictures(r#"<p><img src="a.png""#), None);
        // Text that only looks like a tag, after a character of several bytes.
        assert!(blocks_with_pictures("<p>é < ü <img src=\"a.png\"></p>").is_some());
    }
}
