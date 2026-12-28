//! Mentions in posts (M5-020): `@` and an agent's name as the Agents page shows it, such
//! as `@Codex 2`.

/// Which of `names` the text mentions. Case does not count. Where one name begins
/// another, the longer one wins, so `@Codex 2` mentions "Codex 2" and not "Codex". An `@`
/// right after a letter or digit, as in an address, mentions nobody.
pub fn mentioned<'a>(text: &str, names: &[&'a str]) -> Vec<&'a str> {
    let mut found: Vec<&'a str> = Vec::new();
    let mut before: Option<char> = None;
    for (at, sign) in text.char_indices() {
        let starts = sign == '@' && !before.is_some_and(char::is_alphanumeric);
        before = Some(sign);
        if !starts {
            continue;
        }
        let rest = &text[at + sign.len_utf8()..];
        let longest = names
            .iter()
            .filter(|name| !name.is_empty())
            .filter_map(|name| starts_with(rest, name).map(|length| (length, *name)))
            .filter(|(length, _)| !rest[*length..].starts_with(char::is_alphanumeric))
            .max_by_key(|(length, _)| *length);
        if let Some((_, name)) = longest
            && !found.contains(&name)
        {
            found.push(name);
        }
    }
    found
}

/// How many bytes of `text` are `name`, case aside; `None` when it does not begin with it.
fn starts_with(text: &str, name: &str) -> Option<usize> {
    let mut length = 0;
    let mut chars = text.chars();
    for wanted in name.chars() {
        let given = chars.next()?;
        if !given.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        length += given.len_utf8();
    }
    Some(length)
}

#[cfg(test)]
mod tests {
    use super::mentioned;

    const HERE: [&str; 4] = ["Claude Code", "Codex", "Codex 2", "Ärger"];

    #[test]
    fn a_name_after_an_at_sign_is_mentioned() {
        assert_eq!(mentioned("@Codex please look", &HERE), ["Codex"]);
        assert_eq!(
            mentioned("Done. @claude code, your turn.", &HERE),
            ["Claude Code"]
        );
        assert_eq!(mentioned("(@Codex)", &HERE), ["Codex"]);
        assert_eq!(mentioned("@ärger", &HERE), ["Ärger"]);
    }

    #[test]
    fn the_longer_name_wins() {
        assert_eq!(
            mentioned("@Codex 2 and @Codex", &HERE),
            ["Codex 2", "Codex"]
        );
        assert_eq!(mentioned("@Codex 21", &HERE), ["Codex"]);
    }

    #[test]
    fn names_without_an_at_sign_or_inside_words_are_not_mentions() {
        assert!(mentioned("Codex should look", &HERE).is_empty());
        assert!(mentioned("mail@Codex", &HERE).is_empty());
        assert!(mentioned("@Codexes", &HERE).is_empty());
        assert!(mentioned("@Claude", &HERE).is_empty());
        assert!(mentioned("@", &HERE).is_empty());
        assert!(mentioned("@Codex", &[""]).is_empty());
    }

    #[test]
    fn each_name_counts_once() {
        assert_eq!(mentioned("@Codex @codex @CODEX", &HERE), ["Codex"]);
    }
}
