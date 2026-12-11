//! Custom commands: git commands the user defines once and runs from the command palette, written
//! one per line in the preferences as `Name = git arguments`, e.g.
//! `Last week = log --oneline --since="1 week ago"`. `${branch}` stands for the current
//! branch and `${head}` for the current commit.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CustomCommand {
    pub(crate) name: String,
    /// git's arguments as typed, without `git`.
    pub(crate) command: String,
}

/// Parses the preferences text: one `Name = arguments` per line; other lines are skipped.
pub(crate) fn parse_lines(text: &str) -> Vec<CustomCommand> {
    text.lines()
        .filter_map(|line| {
            let (name, command) = line.split_once('=')?;
            let (name, command) = (name.trim(), command.trim());
            let command = command.strip_prefix("git ").unwrap_or(command).trim();
            (!name.is_empty() && !command.is_empty()).then(|| CustomCommand {
                name: name.to_owned(),
                command: command.to_owned(),
            })
        })
        .collect()
}

/// The inverse of [`parse_lines`].
pub(crate) fn to_lines(commands: &[CustomCommand]) -> String {
    commands
        .iter()
        .map(|command| format!("{} = {}", command.name, command.command))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Splits `command` into arguments like a shell would (quotes and backslashes, no
/// expansion), after replacing the placeholders. `None` if a quote is left open.
pub(crate) fn arguments(
    command: &str,
    branch: Option<&str>,
    head: Option<&str>,
) -> Option<Vec<String>> {
    let command = command
        .replace("${branch}", branch.unwrap_or("HEAD"))
        .replace("${head}", head.unwrap_or("HEAD"));
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            (Some(_), c) => current.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                in_word = true;
            }
            (None, '\\') => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    in_word = true;
                }
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    args.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            (None, c) => {
                current.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if in_word {
        args.push(current);
    }
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_preference_lines() {
        let commands = parse_lines(
            "Last week = log --oneline --since=\"1 week ago\"\n\
             \n\
             broken line\n\
             GC = git gc --auto\n\
             = nameless\n",
        );
        assert_eq!(
            commands,
            [
                CustomCommand {
                    name: "Last week".into(),
                    command: "log --oneline --since=\"1 week ago\"".into(),
                },
                CustomCommand {
                    name: "GC".into(),
                    command: "gc --auto".into(),
                },
            ]
        );
        assert_eq!(parse_lines(&to_lines(&commands)), commands);
    }

    #[test]
    fn splits_like_a_shell_and_fills_placeholders() {
        assert_eq!(
            arguments(
                r#"log --since="1 week ago" 'a b' c\ d ${branch} ${head}"#,
                Some("main"),
                Some("abc123")
            )
            .unwrap(),
            ["log", "--since=1 week ago", "a b", "c d", "main", "abc123"]
        );
        assert_eq!(
            arguments("push origin ${branch}", None, None).unwrap(),
            ["push", "origin", "HEAD"]
        );
        assert_eq!(arguments(r#"commit -m "unclosed"#, None, None), None);
        assert_eq!(arguments(r#"x "" y"#, None, None).unwrap(), ["x", "", "y"]);
    }
}
