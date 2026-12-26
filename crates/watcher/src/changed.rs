//! What is different between a failed Command and the last time it worked (6.6).

use crate::redact::{names_a_secret, redact_secrets};
use protocol::ChangedOption;

/// Most differences kept; more than this is a different Command.
const MAX_CHANGED: usize = 8;
/// Longest kept value, in characters.
const MAX_VALUE_CHARS: usize = 120;

/// The options that differ between `now` and the newest of `earlier` that is
/// the same program with the same first argument. Empty when there is none, or
/// when either line has pipes, `&&` or `;`: no comparison beats a guess.
pub fn changed(now: &str, earlier: &[String]) -> Vec<ChangedOption> {
    let Some(now) = Parsed::new(now) else {
        return Vec::new();
    };
    let Some(before) = earlier
        .iter()
        .filter_map(|text| Parsed::new(text))
        .find(|before| before.what == now.what)
    else {
        return Vec::new();
    };
    let mut names: Vec<&String> = now.options.iter().map(|(name, _)| name).collect();
    names.extend(before.options.iter().map(|(name, _)| name));
    let mut done: Vec<&String> = Vec::new();
    let mut changed = Vec::new();
    for name in names {
        if done.contains(&name) {
            continue;
        }
        done.push(name);
        let (value_now, value_before) = (now.value(name), before.value(name));
        if value_now != value_before {
            changed.push(ChangedOption {
                option: name.clone(),
                now: value_now.map(|value| shown(name, &value)),
                before: value_before.map(|value| shown(name, &value)),
            });
        }
    }
    if changed.len() > MAX_CHANGED {
        return Vec::new();
    }
    changed
}

/// A Command as a program, its first argument, and named options.
struct Parsed {
    /// Program and first plain argument: `python train.py`, `cargo test`.
    what: (String, Option<String>),
    /// Options in the order typed; other plain arguments are `argument 2` on.
    options: Vec<(String, String)>,
}

impl Parsed {
    fn new(text: &str) -> Option<Self> {
        let words = words(text)?;
        let mut words = words.iter().map(String::as_str).peekable();
        let mut options = Vec::new();
        // `CUDA_VISIBLE_DEVICES=1 python …`
        while let Some((name, value)) = words.peek().and_then(|word| assignment(word)) {
            options.push((name.to_string(), value.to_string()));
            words.next();
        }
        let program = words.next()?.rsplit('/').next()?.to_string();
        let mut plain: Vec<&str> = Vec::new();
        while let Some(word) = words.next() {
            if let Some((name, value)) = assignment(word) {
                options.push((name.to_string(), value.to_string()));
            } else if is_option(word) {
                // The next word is taken as its value; both Commands are read
                // the same way, so a switch before a word still compares.
                let value = words.next_if(|next| !is_option(next) && assignment(next).is_none());
                options.push((word.to_string(), value.unwrap_or_default().to_string()));
            } else {
                plain.push(word);
            }
        }
        for (index, word) in plain.iter().enumerate().skip(1) {
            options.push((format!("argument {}", index + 1), (*word).to_string()));
        }
        Some(Parsed {
            what: (program, plain.first().map(|word| (*word).to_string())),
            options,
        })
    }

    /// Every value given for `name`, in order; `None` when it was not given.
    fn value(&self, name: &str) -> Option<String> {
        let values: Vec<&str> = self
            .options
            .iter()
            .filter(|(option, _)| option == name)
            .map(|(_, value)| value.as_str())
            .collect();
        (!values.is_empty()).then(|| values.join(", "))
    }
}

/// `--lr`, `-x`, but not a negative number.
fn is_option(word: &str) -> bool {
    word.len() > 1 && word.starts_with('-') && word.parse::<f64>().is_err()
}

/// `--lr=3` and `lr=3`; not `a/b=c` or a URL.
fn assignment(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let plain = name.trim_start_matches('-');
    let valid = plain
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && plain
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_.-".contains(character));
    valid.then_some((name, value))
}

/// The shell words of one plain Command; `None` for anything more, or for a
/// quote that is not closed.
fn words(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut characters = text.trim().chars();
    while let Some(character) = characters.next() {
        match (quote, character) {
            (Some(open), _) if character == open => quote = None,
            (Some('"'), '$' | '`') => return None,
            (Some('"') | None, '\\') => word
                .get_or_insert_default()
                .push(characters.next().filter(|next| *next != '\n')?),
            (Some(_), _) => word.get_or_insert_default().push(character),
            (None, '\'' | '"') => {
                quote = Some(character);
                word.get_or_insert_default();
            }
            (None, '|' | '&' | ';' | '<' | '>' | '(' | ')' | '`' | '$' | '\n' | '#') => {
                return None
            }
            (None, _) if character.is_whitespace() => words.extend(word.take()),
            (None, _) => word.get_or_insert_default().push(character),
        }
    }
    if quote.is_some() {
        return None;
    }
    words.extend(word);
    (!words.is_empty()).then_some(words)
}

/// A value for the owner's eyes: secrets hidden, bounded.
fn shown(name: &str, value: &str) -> String {
    let named = format!("--{}", name.trim_start_matches('-'));
    if !value.is_empty() && names_a_secret(&named) {
        return "[redacted]".into();
    }
    redact_secrets(value)
        .chars()
        .take(MAX_VALUE_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(now: &str, before: &str) -> Vec<(String, Option<String>, Option<String>)> {
        changed(now, &[before.to_string()])
            .into_iter()
            .map(|option| (option.option, option.now, option.before))
            .collect()
    }

    fn text(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    #[test]
    fn every_way_of_giving_a_value_is_compared() {
        for (now, before, name) in [
            ("python train.py --lr 3", "python train.py --lr 1", "--lr"),
            ("python train.py --lr=3", "python train.py --lr=1", "--lr"),
            ("python train.py --lr 3", "python train.py --lr=1", "--lr"),
            ("python train.py lr=3", "python train.py lr=1", "lr"),
            ("LR=3 python train.py", "LR=1 python train.py", "LR"),
            ("python train.py --lr '3'", "python train.py --lr 1", "--lr"),
        ] {
            assert_eq!(
                one(now, before),
                vec![(name.to_string(), text("3"), text("1"))],
                "{now}"
            );
        }
        assert_eq!(
            one("python t.py --bias -3 ", "python t.py --bias -1"),
            vec![("--bias".to_string(), text("-3"), text("-1"))]
        );
    }

    #[test]
    fn order_spaces_and_the_same_command_are_no_change() {
        assert!(one("python t.py --a 1 --b 2", "python  t.py --b=2 --a 1").is_empty());
        assert!(one("/usr/bin/python t.py", "python t.py").is_empty());
    }

    #[test]
    fn added_removed_and_plain_arguments_are_named() {
        assert_eq!(
            one("cargo test api --release", "cargo test store --locked"),
            vec![
                ("--release".to_string(), text(""), None),
                ("argument 2".to_string(), text("api"), text("store")),
                ("--locked".to_string(), None, text("")),
            ]
        );
    }

    #[test]
    fn the_newest_run_of_the_same_program_counts() {
        let earlier = [
            "python eval.py --lr 9",
            "python train.py --lr 2",
            "python train.py --lr 1",
        ]
        .map(String::from);
        let changed = changed("python train.py --lr 3", &earlier);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].before, text("2"));
    }

    #[test]
    fn a_line_with_more_than_one_command_is_not_compared() {
        for now in [
            "python t.py --lr 3 | tee log",
            "cd a && python t.py --lr 3",
            "python t.py --lr 3; ls",
            "python t.py --lr $LR",
            "python t.py --lr \"$LR\"",
            "python t.py --lr 3 > log",
            "python t.py --lr '3",
            "",
        ] {
            assert!(one(now, "python t.py --lr 1").is_empty(), "{now}");
        }
    }

    #[test]
    fn secret_values_are_hidden_and_a_different_command_is_left_out() {
        assert_eq!(
            one("tool run --api-key abc", "tool run --api-key def"),
            vec![(
                "--api-key".to_string(),
                text("[redacted]"),
                text("[redacted]")
            )]
        );
        let many = (0..9).map(|n| format!(" --o{n} 1")).collect::<String>();
        assert!(one(&format!("tool run{many}"), "tool run").is_empty());
    }
}
