//! What a tab shows besides its title when another tab has the same title: the nearest
//! folder above it that tells them apart. GPUI-free.

/// The folders above the repository at `path`, nearest first; a WSL path ends with its
/// distribution, so the same path in two distributions still differs.
fn ancestors(path: &str) -> Vec<String> {
    let (inner, place) = match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { distro, path } => (path, Some(distro)),
        tenon_backend::Location::Local(path) => (path, None),
    };
    let mut parts: Vec<String> = inner
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    parts.pop();
    parts.reverse();
    parts.extend(place);
    parts
}

/// For each `(title, path)`, the folder name to show after the title: `None` when no
/// other entry has the same title, otherwise the nearest folder above it whose name, at
/// the same distance, no other entry with that title has (`None` if there is none).
pub(crate) fn distinguishers(entries: &[(&str, &str)]) -> Vec<Option<String>> {
    let ancestors: Vec<Vec<String>> = entries.iter().map(|(_, path)| ancestors(path)).collect();
    entries
        .iter()
        .enumerate()
        .map(|(ix, (title, _))| {
            let twins: Vec<usize> = entries
                .iter()
                .enumerate()
                .filter(|(other, (other_title, _))| *other != ix && other_title == title)
                .map(|(other, _)| other)
                .collect();
            if twins.is_empty() {
                return None;
            }
            let own = &ancestors[ix];
            (0..own.len())
                .find(|&depth| {
                    twins
                        .iter()
                        .all(|&twin| ancestors[twin].get(depth) != Some(&own[depth]))
                })
                .map(|depth| own[depth].clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_titles_need_nothing() {
        assert_eq!(
            distinguishers(&[("tenon", "/home/u/tenon"), ("bat", "/tmp/bat")]),
            vec![None, None]
        );
    }

    #[test]
    fn twins_get_the_nearest_folder_that_differs() {
        let entries = [
            ("scratch", "/tmp/agent-gaps/scratch"),
            ("scratch", "/tmp/tenon-review/scratch"),
            ("repo", "/srv/a/x/repo"),
            ("repo", "/srv/b/x/repo"),
            ("bat", "/tmp/bat"),
        ];
        assert_eq!(
            distinguishers(&entries),
            vec![
                Some("agent-gaps".into()),
                Some("tenon-review".into()),
                Some("a".into()),
                Some("b".into()),
                None,
            ]
        );
    }

    #[test]
    fn wsl_twins_differ_by_distribution() {
        let entries = [
            ("repo", r"\\wsl.localhost\Ubuntu\home\u\repo"),
            ("repo", r"\\wsl.localhost\Debian\home\u\repo"),
        ];
        assert_eq!(
            distinguishers(&entries),
            vec![Some("Ubuntu".into()), Some("Debian".into())]
        );
    }

    #[test]
    fn the_same_path_twice_has_nothing_to_show() {
        let entries = [("repo", "/tmp/repo"), ("repo", "/tmp/repo")];
        assert_eq!(distinguishers(&entries), vec![None, None]);
    }
}
