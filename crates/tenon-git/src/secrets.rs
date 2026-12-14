//! Finding and masking values that look like secrets in text that leaves the machine.
//!
//! Pattern based, so it finds known shapes and misses everything else; the UI says so. What
//! it looks for, in this order (an earlier match wins where two overlap):
//!
//! 1. Private key blocks: `-----BEGIN ... PRIVATE KEY-----` through the matching `END`
//!    line, also when the block spans several diff lines.
//! 2. Tokens with a known shape ([`TOKEN_SHAPES`]) and JSON Web Tokens.
//! 3. Passwords in URLs (`scheme://user:password@host`).
//! 4. Values assigned to a name that ends in one of [`SECRET_NAMES`] (`password`, `token`,
//!    `api_key`, ...), quoted or not; see [`assignment_value`] for what counts as a value.
//! 5. Long random-looking strings: see [`is_high_entropy`] for the thresholds.
//!
//! A match is replaced with a placeholder such as `[masked: token]`.

use tenon_model::SecretKind;

/// The text that replaces a value of `kind`.
pub(crate) fn placeholder(kind: SecretKind) -> &'static str {
    match kind {
        SecretKind::PrivateKey => "[masked: private key]",
        SecretKind::Token => "[masked: token]",
        SecretKind::Assignment => "[masked: secret]",
        SecretKind::HighEntropy => "[masked: random string]",
    }
}

/// A token shape: a fixed prefix followed by characters of one class.
struct TokenShape {
    prefix: &'static str,
    chars: fn(u8) -> bool,
    min: usize,
    max: usize,
    /// The part after the prefix must contain an upper-case letter, a lower-case letter
    /// and a digit (for prefixes short enough to occur in ordinary words, like `sk-`).
    mixed: bool,
}

fn alnum(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}
fn upper_digit(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit()
}
fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}
fn url_safe(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}
fn dashed(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-'
}

const fn shape(prefix: &'static str, chars: fn(u8) -> bool, min: usize, max: usize) -> TokenShape {
    TokenShape {
        prefix,
        chars,
        min,
        max,
        mixed: false,
    }
}

/// Known token shapes. Longer prefixes come first so `sk-ant-` wins over `sk-`.
const TOKEN_SHAPES: &[TokenShape] = &[
    // AWS access key ids.
    shape("AKIA", upper_digit, 16, 16),
    shape("ASIA", upper_digit, 16, 16),
    shape("ABIA", upper_digit, 16, 16),
    shape("ACCA", upper_digit, 16, 16),
    // GitHub.
    shape("github_pat_", word, 40, 255),
    shape("ghp_", alnum, 36, 255),
    shape("gho_", alnum, 36, 255),
    shape("ghu_", alnum, 36, 255),
    shape("ghs_", alnum, 36, 255),
    shape("ghr_", alnum, 36, 255),
    // GitLab.
    shape("glpat-", url_safe, 20, 255),
    shape("gldt-", url_safe, 20, 255),
    shape("glrt-", url_safe, 20, 255),
    // Slack.
    shape("xoxb-", dashed, 10, 255),
    shape("xoxa-", dashed, 10, 255),
    shape("xoxp-", dashed, 10, 255),
    shape("xoxr-", dashed, 10, 255),
    shape("xoxs-", dashed, 10, 255),
    // Google API keys.
    shape("AIza", url_safe, 35, 35),
    // Stripe secret and restricted keys.
    shape("sk_live_", alnum, 16, 255),
    shape("sk_test_", alnum, 16, 255),
    shape("rk_live_", alnum, 16, 255),
    shape("rk_test_", alnum, 16, 255),
    // Anthropic, then OpenAI style keys (`sk-proj-...`, `sk-...`).
    shape("sk-ant-", url_safe, 20, 255),
    TokenShape {
        prefix: "sk-",
        chars: url_safe,
        min: 20,
        max: 255,
        mixed: true,
    },
    // npm, PyPI and Hugging Face tokens.
    shape("npm_", alnum, 36, 36),
    shape("pypi-", url_safe, 50, 255),
    shape("hf_", alnum, 34, 255),
];

/// Lower-cased name endings that mark an assignment as a secret (`DB_PASSWORD`,
/// `authToken`, `"api-key":`).
const SECRET_NAMES: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "accesskey",
    "access_key",
    "secretkey",
    "secret_key",
    "privatekey",
    "private_key",
];

/// Lower-cased fragments that mark a value as a placeholder rather than a secret.
const PLACEHOLDERS: &[&str] = &[
    "${",
    "{{",
    "%(",
    "<",
    "example",
    "changeme",
    "change_me",
    "placeholder",
    "your_",
    "your-",
    "redacted",
    "process.env",
    "os.environ",
    "getenv",
];

/// Shortest string the entropy rule looks at.
pub(crate) const HIGH_ENTROPY_MIN_LEN: usize = 32;
/// Shannon entropy, in bits per character, from which a string counts as random. Strings
/// must also mix upper-case letters, lower-case letters and digits, so hexadecimal (at most
/// 4 bits per character: commit ids, checksums) never counts.
pub(crate) const HIGH_ENTROPY_MIN_BITS: f64 = 4.2;
/// Strings with at least this share (percent) of their characters in lower-case words
/// (see [`word_like_percent`]) are names, not random strings.
pub(crate) const WORD_LIKE_MAX_PERCENT: usize = 70;

/// One value found in a line: the byte range to replace and its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Finding {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) kind: SecretKind,
}

/// Where a line stands with respect to an armored block (`-----BEGIN ...-----`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum KeyBlock {
    #[default]
    Outside,
    /// Inside a private key: lines are dropped.
    Inside,
    /// Inside a public block (a public key, certificate or signature): lines are sent as
    /// they are, since their base64 is not secret and would only look random.
    Public,
}

/// What masking did to one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Masked {
    /// The line, with any secrets replaced; the kinds found, in order.
    Line(String, Vec<SecretKind>),
    /// The line is inside a private key block and is left out entirely.
    Dropped,
}

/// Masks one line of text. `block` carries the private key state from the previous line
/// of the same text (or the same side of a diff) and is updated.
pub(crate) fn mask_line(line: &str, block: &mut KeyBlock) -> Masked {
    if *block == KeyBlock::Public {
        if line.contains("-----END ") {
            *block = KeyBlock::Outside;
        }
        return Masked::Line(line.to_owned(), Vec::new());
    }
    if key_begin(line).is_none() && public_begin(line) {
        *block = KeyBlock::Public;
        return Masked::Line(line.to_owned(), Vec::new());
    }
    if *block == KeyBlock::Inside {
        match key_end(line) {
            None => return Masked::Dropped,
            Some(end) => {
                *block = KeyBlock::Outside;
                let rest = &line[end..];
                let Masked::Line(text, kinds) = mask_line(rest, block) else {
                    return Masked::Dropped;
                };
                if text.trim().is_empty() {
                    return Masked::Dropped;
                }
                return Masked::Line(text, kinds);
            }
        }
    }
    if let Some((begin, after)) = key_begin(line) {
        let (end, inside) = match key_end(&line[after..]) {
            Some(end) => (after + end, false),
            None => (line.len(), true),
        };
        let Masked::Line(head, mut kinds) = mask_line(&line[..begin], &mut KeyBlock::Outside)
        else {
            return Masked::Dropped;
        };
        let mut text = head;
        text.push_str(placeholder(SecretKind::PrivateKey));
        kinds.push(SecretKind::PrivateKey);
        if inside {
            *block = KeyBlock::Inside;
        } else if let Masked::Line(tail, tail_kinds) = mask_line(&line[end..], block) {
            text.push_str(&tail);
            kinds.extend(tail_kinds);
        }
        return Masked::Line(text, kinds);
    }
    let findings = find(line);
    if findings.is_empty() {
        return Masked::Line(line.to_owned(), Vec::new());
    }
    let mut text = String::with_capacity(line.len());
    let mut at = 0;
    for finding in &findings {
        text.push_str(&line[at..finding.start]);
        text.push_str(placeholder(finding.kind));
        at = finding.end;
    }
    text.push_str(&line[at..]);
    Masked::Line(text, findings.iter().map(|f| f.kind).collect())
}

/// Masks every line of `text` (a file, not a diff); returns the text and the 1-based lines
/// where something was masked.
pub(crate) fn mask_text(text: &str) -> (String, Vec<(u32, SecretKind)>) {
    let mut block = KeyBlock::Outside;
    let mut out = String::with_capacity(text.len());
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        match mask_line(line, &mut block) {
            Masked::Line(line, kinds) => {
                let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
                found.extend(kinds.into_iter().map(|kind| (number, kind)));
                out.push_str(&line);
                out.push('\n');
            }
            Masked::Dropped => {}
        }
    }
    (out, found)
}

/// Start and end of a `-----BEGIN ... PRIVATE KEY-----` marker in `line`.
fn key_begin(line: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(found) = line[from..].find("-----BEGIN ") {
        let start = from + found;
        let rest = &line[start + 11..];
        let label_end = rest.find("-----")?;
        if rest[..label_end].contains("PRIVATE KEY") {
            return Some((start, start + 11 + label_end + 5));
        }
        from = start + 11;
    }
    None
}

/// Whether `line` starts an armored block that is not a private key and does not end on
/// the same line.
fn public_begin(line: &str) -> bool {
    let Some(start) = line.find("-----BEGIN ") else {
        return false;
    };
    let rest = &line[start + 11..];
    rest.find("-----").is_some_and(|end| {
        !rest[..end].contains("PRIVATE") && !rest[end + 5..].contains("-----END ")
    })
}

/// End (just past the closing dashes) of a `-----END ... PRIVATE KEY-----` marker.
fn key_end(line: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = line[from..].find("-----END ") {
        let start = from + found;
        let rest = &line[start + 9..];
        let label_end = rest.find("-----")?;
        if rest[..label_end].contains("PRIVATE KEY") {
            return Some(start + 9 + label_end + 5);
        }
        from = start + 9;
    }
    None
}

/// Every secret in `line` (outside private key blocks), sorted and not overlapping.
pub(crate) fn find(line: &str) -> Vec<Finding> {
    let mut found = Vec::new();
    tokens(line, &mut found);
    jwts(line, &mut found);
    url_passwords(line, &mut found);
    assignments(line, &mut found);
    high_entropy(line, &mut found);
    // Earlier rules win; drop later findings that overlap them.
    let mut kept: Vec<Finding> = Vec::with_capacity(found.len());
    for finding in found {
        if kept
            .iter()
            .all(|k| finding.end <= k.start || finding.start >= k.end)
        {
            kept.push(finding);
        }
    }
    kept.sort_by_key(|f| f.start);
    kept
}

fn tokens(line: &str, found: &mut Vec<Finding>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let boundary = i == 0 || !word(bytes[i - 1]);
        let mut matched = None;
        if boundary {
            for shape in TOKEN_SHAPES {
                if !bytes[i..].starts_with(shape.prefix.as_bytes()) {
                    continue;
                }
                let body_start = i + shape.prefix.len();
                let body_len = bytes[body_start..]
                    .iter()
                    .take_while(|&&b| (shape.chars)(b))
                    .count();
                let end = body_start + body_len;
                if body_len < shape.min || body_len > shape.max {
                    continue;
                }
                // The token must end at a word boundary, not run on into other characters.
                if bytes.get(end).is_some_and(|&b| b.is_ascii_alphanumeric()) {
                    continue;
                }
                if shape.mixed && !mixed_classes(&bytes[body_start..end]) {
                    continue;
                }
                matched = Some(end);
                break;
            }
        }
        if let Some(end) = matched {
            found.push(Finding {
                start: i,
                end,
                kind: SecretKind::Token,
            });
            i = end;
        } else {
            i += 1;
        }
    }
}

/// `eyJ<header>.eyJ<payload>.<signature>`, base64url.
fn jwts(line: &str, found: &mut Vec<Finding>) {
    let bytes = line.as_bytes();
    let b64 = |b: u8| url_safe(b);
    let mut from = 0;
    while let Some(offset) = line[from..].find("eyJ") {
        let start = from + offset;
        from = start + 3;
        if start > 0 && word(bytes[start - 1]) {
            continue;
        }
        let header = bytes[start..].iter().take_while(|&&b| b64(b)).count();
        let mut at = start + header;
        if header < 10 || bytes.get(at) != Some(&b'.') {
            continue;
        }
        at += 1;
        if !bytes[at..].starts_with(b"eyJ") {
            continue;
        }
        let payload = bytes[at..].iter().take_while(|&&b| b64(b)).count();
        at += payload;
        if payload < 10 || bytes.get(at) != Some(&b'.') {
            continue;
        }
        at += 1;
        let signature = bytes[at..].iter().take_while(|&&b| b64(b)).count();
        at += signature;
        found.push(Finding {
            start,
            end: at,
            kind: SecretKind::Token,
        });
        from = at;
    }
}

/// The password of `scheme://user:password@host`.
fn url_passwords(line: &str, found: &mut Vec<Finding>) {
    let bytes = line.as_bytes();
    let mut from = 0;
    while let Some(offset) = line[from..].find("://") {
        let user_start = from + offset + 3;
        from = user_start;
        let authority = bytes[user_start..]
            .iter()
            .take_while(|&&b| !matches!(b, b'/' | b'?' | b'#' | b'"' | b'\'' | b'`' | b' ' | b'\t'))
            .count();
        let authority = &line[user_start..user_start + authority];
        let Some(at) = authority.rfind('@') else {
            continue;
        };
        let Some(colon) = authority[..at].find(':') else {
            continue;
        };
        let password = &authority[colon + 1..at];
        if password.is_empty()
            || is_placeholder(password)
            || password.bytes().any(|b| b"[]{}<>".contains(&b))
        {
            continue;
        }
        found.push(Finding {
            start: user_start + colon + 1,
            end: user_start + at,
            kind: SecretKind::Assignment,
        });
    }
}

fn ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

/// `name = "value"`, `name: value`, `"name": "value"`, `name := value`, `name => 'value'`
/// where `name` ends in one of [`SECRET_NAMES`].
fn assignments(line: &str, found: &mut Vec<Finding>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !ident_char(bytes[i]) || (i > 0 && ident_char(bytes[i - 1])) {
            i += 1;
            continue;
        }
        let end = i + bytes[i..].iter().take_while(|&&b| ident_char(b)).count();
        let name = line[i..end].to_ascii_lowercase();
        i = end;
        if !SECRET_NAMES.iter().any(|suffix| name.ends_with(suffix)) {
            continue;
        }
        if let Some((start, end)) = assignment_value(line, end) {
            found.push(Finding {
                start,
                end,
                kind: SecretKind::Assignment,
            });
            i = end;
        }
    }
}

/// The value assigned after a secret's name ends at `at`, as a byte range of `line`.
///
/// After an optional closing quote of the name, the separator is `=`, `:`, `:=` or `=>`
/// (not `==`). A quoted value counts from 6 characters without whitespace; an unquoted one
/// (up to whitespace or `&`) from 8 characters, with both letters and digits and nothing
/// but letters, digits and `-_+/=.@!#%^*~` (so types and expressions such as
/// `token: Token`, `token: &a::Token1` or `password = read_password()` are left alone).
/// Placeholders (`${VAR}`, `changeme`, `your_token`, `****`, a secret's name itself such as
/// `"password"`) never count.
pub(crate) fn assignment_value(line: &str, at: usize) -> Option<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut i = at;
    if matches!(bytes.get(i), Some(b'"' | b'\'')) {
        i += 1;
    }
    while bytes.get(i).is_some_and(|b| *b == b' ' || *b == b'\t') {
        i += 1;
    }
    match (bytes.get(i), bytes.get(i + 1)) {
        (Some(b':'), Some(b'=')) | (Some(b'='), Some(b'>')) => i += 2,
        (Some(b'='), Some(b'=')) => return None,
        (Some(b':' | b'='), _) => i += 1,
        _ => return None,
    }
    while bytes.get(i).is_some_and(|b| *b == b' ' || *b == b'\t') {
        i += 1;
    }
    let (start, end, quoted) = match bytes.get(i) {
        Some(&quote @ (b'"' | b'\'' | b'`')) => {
            let start = i + 1;
            let len = bytes[start..].iter().position(|&b| b == quote)?;
            (start, start + len, true)
        }
        Some(_) => {
            let len = bytes[i..]
                .iter()
                .take_while(|&&b| !b.is_ascii_whitespace() && b != b'&')
                .count();
            let mut end = i + len;
            while end > i && matches!(bytes[end - 1], b',' | b';') {
                end -= 1;
            }
            (i, end, false)
        }
        None => return None,
    };
    let value = &line[start..end];
    let min = if quoted { 6 } else { 8 };
    if value.len() < min
        || value.bytes().any(|b| b.is_ascii_whitespace())
        || is_placeholder(value)
        || value.bytes().all(|b| b == value.as_bytes()[0])
    {
        return None;
    }
    if !quoted {
        let has_digit = value.bytes().any(|b| b.is_ascii_digit());
        let has_letter = value.bytes().any(|b| b.is_ascii_alphabetic());
        if !has_digit
            || !has_letter
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_+/=.@!#%^*~".contains(&b))
        {
            return None;
        }
    }
    Some((start, end))
}

fn is_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    PLACEHOLDERS.iter().any(|p| lower.contains(p))
        || SECRET_NAMES.contains(&lower.as_str())
        || lower.starts_with('$')
        || lower.starts_with('%')
        || lower
            .bytes()
            .all(|b| matches!(b, b'*' | b'x' | b'.' | b'#'))
}

fn base64_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'_' | b'-')
}

/// Runs of base64 / base64url characters that [`is_high_entropy`].
fn high_entropy(line: &str, found: &mut Vec<Finding>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !base64_char(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        let end = i + bytes[i..].iter().take_while(|&&b| base64_char(b)).count();
        i = end;
        let candidate = &line[start..end];
        // A data URI (`data:image/png;base64,...`) is content, not a credential, and the
        // path of a URL is made of ids (credentials in URLs are found by the rules above).
        if line[..start].ends_with("base64,") || in_url(line, start) {
            continue;
        }
        if is_high_entropy(candidate) {
            found.push(Finding {
                start,
                end,
                kind: SecretKind::HighEntropy,
            });
        }
    }
}

/// Whether `at` is inside a URL: the text from the last whitespace or quote before it has
/// `://`.
fn in_url(line: &str, at: usize) -> bool {
    let start = line[..at]
        .rfind(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '(' | '<'))
        .map_or(0, |i| i + 1);
    line[start..at].contains("://")
}

/// Whether `word` (a run of base64 characters) looks like a random secret: at least
/// [`HIGH_ENTROPY_MIN_LEN`] characters, upper- and lower-case letters and digits mixed (also
/// within its longest part between `/`, `_`, `-` and `=`, which has at least half that
/// length), a
/// Shannon entropy of at least [`HIGH_ENTROPY_MIN_BITS`] per character, less than
/// [`WORD_LIKE_MAX_PERCENT`] of it in lower-case words, not a Subresource
/// Integrity hash (`sha512-...`) and not base64 of readable text (test fixtures).
pub(crate) fn is_high_entropy(word: &str) -> bool {
    let trimmed = word.trim_matches(|c| matches!(c, '-' | '_' | '/' | '='));
    if trimmed.len() < HIGH_ENTROPY_MIN_LEN || !mixed_classes(trimmed.as_bytes()) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if ["sha1-", "sha256-", "sha384-", "sha512-"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return false;
    }
    // Paths, URLs, names and `KEY=value` pairs come in segments; random base64 has long
    // ones that mix the character classes themselves.
    let longest = trimmed
        .split(['/', '_', '-', '='])
        .max_by_key(|segment| segment.len())
        .unwrap_or(trimmed);
    if longest.len() < HIGH_ENTROPY_MIN_LEN / 2 || !mixed_classes(longest.as_bytes()) {
        return false;
    }
    if entropy(trimmed.as_bytes()) < HIGH_ENTROPY_MIN_BITS {
        return false;
    }
    if word_like_percent(trimmed.as_bytes()) >= WORD_LIKE_MAX_PERCENT {
        return false;
    }
    !decodes_to_text(trimmed)
}

/// How much of `bytes`, in percent, is in words: a capital and two or more lower-case
/// letters, or three or more lower-case letters, as in `camelCase` and `PascalCase` names.
/// Random base64 of 32 characters stays below 69% in 998 cases of 1000.
fn word_like_percent(bytes: &[u8]) -> usize {
    let mut in_words = 0;
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_lowercase() {
            i += 1;
            continue;
        }
        let run = bytes[i..]
            .iter()
            .take_while(|b| b.is_ascii_lowercase())
            .count();
        let capital = i > 0 && bytes[i - 1].is_ascii_uppercase();
        if capital && run >= 2 {
            in_words += run + 1;
        } else if run >= 3 {
            in_words += run;
        }
        i += run;
    }
    in_words * 100 / bytes.len().max(1)
}

fn mixed_classes(bytes: &[u8]) -> bool {
    bytes.iter().any(u8::is_ascii_uppercase)
        && bytes.iter().any(u8::is_ascii_lowercase)
        && bytes.iter().any(u8::is_ascii_digit)
}

/// Shannon entropy of `bytes`, in bits per byte.
pub(crate) fn entropy(bytes: &[u8]) -> f64 {
    let mut counts = [0u32; 256];
    for &b in bytes {
        counts[b as usize] += 1;
    }
    let len = bytes.len() as f64;
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = f64::from(c) / len;
            -p * p.log2()
        })
        .sum()
}

/// Whether `text` is base64 (standard or URL alphabet) of mostly printable ASCII.
fn decodes_to_text(text: &str) -> bool {
    let value = |b: u8| -> Option<u32> {
        Some(match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let mut decoded = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for b in text.bytes().filter(|&b| b != b'=') {
        let Some(v) = value(b) else { return false };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            decoded.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    if decoded.is_empty() {
        return false;
    }
    let printable = decoded
        .iter()
        .filter(|&&b| b == b'\n' || b == b'\t' || b == b'\r' || (0x20..0x7f).contains(&b))
        .count();
    printable * 10 >= decoded.len() * 9
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str) -> Vec<SecretKind> {
        find(line).into_iter().map(|f| f.kind).collect()
    }

    fn masked(line: &str) -> String {
        match mask_line(line, &mut KeyBlock::Outside) {
            Masked::Line(text, _) => text,
            Masked::Dropped => String::new(),
        }
    }

    #[test]
    fn known_tokens() {
        let cases = [
            "AKIAIOSFODNN7EXAMPLE",
            concat!("ghp", "_aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789"),
            concat!(
                "github",
                "_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ"
            ),
            concat!("glpat", "-xxxxyyyyzzzz11112222"),
            concat!("xoxb", "-1234567890-abcdefghij"),
            concat!("AIza", "SyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q"),
            concat!("sk_", "live_4eC39HqLyjWDarjtT1zdp7dc"),
            concat!("sk-ant", "-api03-abcdefghijklmnopqrstuvwxyz012345"),
            "sk-proj-Ab3dEf6hIj9kLm2nOp5qRs8t",
            concat!("npm", "_abcdefghijklmnopqrstuvwxyz0123456789"),
            concat!("hf", "_abcdefghijklmnopqrstuvwxyzABCDEFGH"),
        ];
        for token in cases {
            let line = format!("let key = call(\"{token}\");");
            assert_eq!(kinds(&line), [SecretKind::Token], "{token}");
            assert_eq!(masked(&line), "let key = call(\"[masked: token]\");");
        }
    }

    #[test]
    fn jwt() {
        let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        assert_eq!(
            masked(&format!("Authorization: Bearer {jwt}")),
            "Authorization: Bearer [masked: token]"
        );
    }

    #[test]
    fn ordinary_words_are_not_tokens() {
        for line in [
            "let task-runner = sk-learn;",
            "// ask-me-anything-about-the-weather-today",
            "fn risk_assessment_for_the_whole_project_2024() {}",
            "AKIA is the prefix of AWS keys",
        ] {
            assert!(find(line).is_empty(), "{line}");
        }
    }

    #[test]
    fn url_passwords() {
        assert_eq!(
            masked("DATABASE_URL=postgres://app:s3cr3t-Pass@db.internal:5432/app"),
            "DATABASE_URL=postgres://app:[masked: secret]@db.internal:5432/app"
        );
        assert!(find("see https://user@example.com/x and https://example.com:8080/").is_empty());
        assert!(find("redis://:${REDIS_PASSWORD}@localhost").is_empty());
    }

    #[test]
    fn assignments() {
        assert_eq!(
            masked(r#"password = "hunter22""#),
            r#"password = "[masked: secret]""#
        );
        assert_eq!(
            masked(r#"  "api_key": "abc123def456","#),
            r#"  "api_key": "[masked: secret]","#
        );
        assert_eq!(
            masked("DB_PASSWORD=Tr0ub4dor3"),
            "DB_PASSWORD=[masked: secret]"
        );
        assert_eq!(
            masked("GET /hook?token=a1b2c3d4e5f6&x=1"),
            "GET /hook?token=[masked: secret]&x=1"
        );
        assert_eq!(
            masked("    clientSecret: 9f8e7d6c5b4a;"),
            "    clientSecret: [masked: secret];"
        );
        assert_eq!(
            masked("token := 'q1w2e3r4t5'"),
            "token := '[masked: secret]'"
        );
        for line in [
            "password: String,",
            "let token = read_token()?;",
            "if password == \"hunter22\" {",
            "secret: SecretString,",
            "password = \"${DB_PASSWORD}\"",
            "api_key = \"your_api_key_here\"",
            "token_type = \"bearer\"",
            "max_tokens = 4096",
            "password = \"********\"",
            "let message = \"Enter your password: \";",
            "pwd = os.getcwd()",
            "token: Option<String>,",
            "token: &xdg_activation_token_v1::XdgActivationTokenV1,",
            "pub frag_token: crate::__u32,",
            "password: \"secret\".into(),",
            "\"password\": \"\",",
        ] {
            assert!(find(line).is_empty(), "{line}: {:?}", find(line));
        }
    }

    #[test]
    fn high_entropy() {
        let line = "let signing = \"Zx9Qv2Lm8Rt4Wn6Kp1Bs7Hd3Fg5Jc0YaEuTiOo\";";
        assert_eq!(kinds(line), [SecretKind::HighEntropy]);
        for line in [
            // Commit ids and checksums are hexadecimal.
            "checksum = \"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08\"",
            "commit 2fd4e1c67a2d28fced849ee1bb76e7391b93eb12",
            "BAT_COMMIT=2022c8887a67eaec0317610254161a78a94e1090",
            "https://github.com/rust-lang/rust/blob/b1277d04db0dc8009037e872a1be7cdc2bd74a43/LICENSE-MIT",
            // Subresource Integrity hashes.
            "\"integrity\": \"sha512-Rf3NbHmgPwBBjaZ9W8vU1KhYqDdLxQmzYTcVnC3K5rbGWU7wtHQ8NpsRk2Jj0x6PZ4ShFqMvEaLiOyzCBXDuA==\"",
            // Base64 of readable text, as test fixtures have.
            "const FIXTURE: &str = \"VGhlIHF1aWNrIGJyb3duIGZveCBqdW1wcyBvdmVyIHRoZSBsYXp5IGRvZyAxMjM0NQ==\";",
            // Long identifiers and paths.
            "fn handles_utf8_input_correctly_when_given_2_arguments_and_a_flag() {}",
            "use crate::ui::history::LogRowsForTheVisibleRange2Builder;",
            "fn testHandlesUtf8InputCorrectlyWhenGiven2Args() {}",
            "pub(crate) struct TransformShaperRgbQ2_13OptAvx512<T> {}",
            "[slides](https://docs.google.com/presentation/d/1qi2j-SZuzew7Rrf5VKEPDZAQQEitV40k9fKvwJNyicM/edit)",
            "import \"src/components/Settings2/AdvancedPreferencesPanelV3.tsx\";",
            "let uuid = \"123e4567-e89b-12d3-a456-426614174000\";",
            "<img src=\"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==\">",
        ] {
            assert!(find(line).is_empty(), "{line}: {:?}", find(line));
        }
    }

    #[test]
    fn random_strings_are_found() {
        // A deterministic generator: most random base64 strings of 40 characters count.
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut hits = 0;
        for _ in 0..200 {
            let mut word = String::new();
            for _ in 0..40 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                word.push(alphabet[(state % 64) as usize] as char);
            }
            hits += usize::from(is_high_entropy(&word));
        }
        assert!(hits >= 190, "{hits} of 200");
    }

    #[test]
    fn private_key_blocks() {
        let mut block = KeyBlock::Outside;
        let lines = [
            "const KEY: &str = \"",
            "-----BEGIN RSA PRIVATE KEY-----",
            "MIIEpAIBAAKCAQEA1c7+9z5Pad7OejecsQ0bu3aumf",
            "-----END RSA PRIVATE KEY-----\";",
            "fn main() {}",
        ];
        let out: Vec<Masked> = lines.iter().map(|l| mask_line(l, &mut block)).collect();
        assert_eq!(out[0], Masked::Line(lines[0].into(), vec![]));
        assert_eq!(
            out[1],
            Masked::Line("[masked: private key]".into(), vec![SecretKind::PrivateKey])
        );
        assert_eq!(out[2], Masked::Dropped);
        assert_eq!(out[3], Masked::Line("\";".into(), vec![]));
        assert_eq!(out[4], Masked::Line(lines[4].into(), vec![]));
        assert_eq!(
            masked("k = \"-----BEGIN PRIVATE KEY-----\\nMIIB\\n-----END PRIVATE KEY-----\" # x"),
            "k = \"[masked: private key]\" # x"
        );
        // Public keys and certificates are not secrets, and their base64 is sent as it is.
        assert!(key_begin("-----BEGIN PUBLIC KEY-----").is_none());
        let mut block = KeyBlock::Outside;
        let random = "mQINBGc7Zx9Qv2Lm8Rt4Wn6Kp1Bs7Hd3Fg5Jc0YaEuTiOo";
        assert!(!find(random).is_empty());
        for line in [
            "-----BEGIN PGP PUBLIC KEY BLOCK-----",
            "",
            random,
            "-----END PGP PUBLIC KEY BLOCK-----",
        ] {
            assert_eq!(
                mask_line(line, &mut block),
                Masked::Line(line.into(), vec![])
            );
        }
        assert_eq!(block, KeyBlock::Outside);
    }

    #[test]
    fn text_lines() {
        let (text, found) = mask_text("a\npassword = \"hunter22\"\nb\n");
        assert_eq!(text, "a\npassword = \"[masked: secret]\"\nb\n");
        assert_eq!(found, [(2, SecretKind::Assignment)]);
    }
}
