//! What the menu bar icon and the notifications say about sorting in
//! without a window (#119). Pure: outcomes in, texts out.

use std::collections::{BTreeMap, BTreeSet};

use crate::intake::Problem;
use crate::menu::Lang;

/// What a run did, as far as it is worth telling.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub source: String,
    pub problem: Option<Problem>,
    /// With a problem: something is waiting to be sorted in.
    pub waiting: bool,
    pub copied: usize,
    pub trashed: usize,
    /// Paths that could not be sorted in.
    pub kept: Vec<String>,
    /// A folder that got new files.
    pub target: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Trouble {
    Problem(Problem),
    Kept(BTreeSet<String>),
}

/// The last result and the problems still open, one per watched folder.
#[derive(Default)]
pub struct Journal {
    last: Option<(String, usize)>,
    troubles: BTreeMap<String, Trouble>,
}

/// Something new to tell.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    source: String,
    copied: usize,
    trashed: usize,
    target: Option<String>,
    trouble: Option<Trouble>,
}

/// A notification: its texts, and what a click opens.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub source: String,
    pub title: String,
    pub body: String,
    /// The folder to open; None for the settings.
    pub folder: Option<String>,
}

impl News {
    pub fn message(&self, lang: Lang) -> Message {
        let name = name(&self.source);
        let mut lines = Vec::new();
        if self.copied > 0 {
            lines.push(format!("{}.", sorted_text(lang, name, self.copied)));
        }
        if self.trashed > 0 {
            lines.push(match lang {
                Lang::De => "Die Originale liegen im Papierkorb.".into(),
                Lang::En => "The originals are in the Trash.".into(),
            });
        }
        if let Some(trouble) = &self.trouble {
            lines.push(format!("{}.", trouble_text(lang, name, trouble)));
        }
        let title = match (lang, self.copied > 0) {
            (Lang::De, true) => "Neue Fotos einsortiert",
            (Lang::De, false) => "Einsortieren nicht möglich",
            (Lang::En, true) => "New photos sorted in",
            (Lang::En, false) => "Couldn't sort in",
        };
        Message {
            source: self.source.clone(),
            title: title.into(),
            body: lines.join(" "),
            folder: self.target.clone().filter(|_| self.copied > 0),
        }
    }
}

fn name(source: &str) -> &str {
    source.trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(source)
}

impl Journal {
    /// Notes what a run did. A problem is news once, until it is solved.
    pub fn note(&mut self, outcome: Outcome) -> Option<News> {
        let Outcome { source, problem, waiting, copied, trashed, kept, target } = outcome;
        let trouble = match problem {
            Some(problem) if waiting => Some(Trouble::Problem(problem)),
            Some(_) => None,
            None if kept.is_empty() => None,
            None => Some(Trouble::Kept(kept.into_iter().collect())),
        };
        let known = match (self.troubles.get(&source), &trouble) {
            (Some(Trouble::Kept(old)), Some(Trouble::Kept(new))) => new.is_subset(old),
            (old, new) => old == new.as_ref(),
        };
        match &trouble {
            Some(trouble) => self.troubles.insert(source.clone(), trouble.clone()),
            None => self.troubles.remove(&source),
        };
        if copied > 0 {
            self.last = Some((source.clone(), copied));
        }
        let trouble = trouble.filter(|_| !known);
        (copied > 0 || trouble.is_some()).then_some(News { source, copied, trashed, target, trouble })
    }

    /// Forgets the problems of folders that are not watched any more.
    pub fn keep_only(&mut self, watched: &[String]) {
        self.troubles.retain(|source, _| watched.contains(source));
    }

    /// The first line of the menu: an open problem, else the last result.
    pub fn status(&self, lang: Lang) -> String {
        if let Some((source, trouble)) = self.troubles.iter().next() {
            return trouble_text(lang, name(source), trouble);
        }
        match (&self.last, lang) {
            (Some((source, n)), Lang::De) => format!("Zuletzt: {}", sorted_text(lang, name(source), *n)),
            (Some((source, n)), Lang::En) => format!("Last: {}", sorted_text(lang, name(source), *n)),
            (None, Lang::De) => "Wartet auf neue Fotos".into(),
            (None, Lang::En) => "Waiting for new photos".into(),
        }
    }
}

fn sorted_text(lang: Lang, name: &str, n: usize) -> String {
    match (lang, n) {
        (Lang::De, 1) => format!("1 Datei aus „{name}“ einsortiert"),
        (Lang::De, _) => format!("{n} Dateien aus „{name}“ einsortiert"),
        (Lang::En, 1) => format!("1 file from “{name}” sorted in"),
        (Lang::En, _) => format!("{n} files from “{name}” sorted in"),
    }
}

fn trouble_text(lang: Lang, name: &str, trouble: &Trouble) -> String {
    match (lang, trouble) {
        (Lang::De, Trouble::Problem(p)) => format!(
            "„{name}“ nicht einsortiert: {}",
            match p {
                Problem::NoTarget => "Kein Zielordner gewählt",
                Problem::TargetMissing => "Zielordner nicht erreichbar",
                Problem::TargetReadOnly => "Zielordner lässt sich nicht beschreiben",
                Problem::TargetInSource => "Zielordner liegt in diesem Ordner",
                Problem::SourceMissing => "Ordner nicht mehr da",
            }
        ),
        (Lang::En, Trouble::Problem(p)) => format!(
            "“{name}” not sorted in: {}",
            match p {
                Problem::NoTarget => "no target folder chosen",
                Problem::TargetMissing => "target folder can't be reached",
                Problem::TargetReadOnly => "target folder can't be written to",
                Problem::TargetInSource => "target folder lies in this folder",
                Problem::SourceMissing => "folder is gone",
            }
        ),
        (Lang::De, Trouble::Kept(k)) if k.len() == 1 => format!("1 Datei aus „{name}“ konnte nicht einsortiert werden"),
        (Lang::De, Trouble::Kept(k)) => format!("{} Dateien aus „{name}“ konnten nicht einsortiert werden", k.len()),
        (Lang::En, Trouble::Kept(k)) if k.len() == 1 => format!("1 file from “{name}” couldn't be sorted in"),
        (Lang::En, Trouble::Kept(k)) => format!("{} files from “{name}” couldn't be sorted in", k.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(problem: Problem, waiting: bool) -> Outcome {
        Outcome { source: "/Volumes/Karte".into(), problem: Some(problem), waiting, ..Outcome::default() }
    }

    fn copied(copied: usize) -> Outcome {
        Outcome { source: "/Volumes/Karte".into(), copied, ..Outcome::default() }
    }

    fn kept(paths: &[&str]) -> Outcome {
        Outcome { kept: paths.iter().map(|p| p.to_string()).collect(), ..copied(0) }
    }

    #[test]
    fn says_what_was_sorted_in_last() {
        let mut journal = Journal::default();
        assert_eq!(journal.status(Lang::De), "Wartet auf neue Fotos");
        assert!(journal.note(copied(0)).is_none(), "nothing new, nothing to tell");
        assert!(journal.note(copied(1)).is_some());
        assert_eq!(journal.status(Lang::De), "Zuletzt: 1 Datei aus „Karte“ einsortiert");
        journal.note(copied(12));
        assert_eq!(journal.status(Lang::En), "Last: 12 files from “Karte” sorted in");
    }

    #[test]
    fn tells_a_problem_once_until_it_is_solved() {
        let mut journal = Journal::default();
        assert!(journal.note(problem(Problem::TargetMissing, false)).is_none(), "nothing waits");
        assert!(journal.note(problem(Problem::TargetMissing, true)).is_some());
        assert!(journal.note(problem(Problem::TargetMissing, true)).is_none());
        assert_eq!(journal.status(Lang::De), "„Karte“ nicht einsortiert: Zielordner nicht erreichbar");
        assert!(journal.note(problem(Problem::TargetReadOnly, true)).is_some(), "another problem");
        assert!(journal.note(copied(3)).is_some());
        assert_eq!(journal.status(Lang::De), "Zuletzt: 3 Dateien aus „Karte“ einsortiert");
        assert!(journal.note(problem(Problem::TargetReadOnly, true)).is_some(), "back again");
    }

    #[test]
    fn writes_the_notification() {
        let mut journal = Journal::default();
        let outcome = Outcome { trashed: 2, target: Some("/Fotos/2026/12".into()), ..copied(2) };
        let message = journal.note(outcome).unwrap().message(Lang::De);
        assert_eq!(message.title, "Neue Fotos einsortiert");
        assert_eq!(message.body, "2 Dateien aus „Karte“ einsortiert. Die Originale liegen im Papierkorb.");
        assert_eq!(message.folder.as_deref(), Some("/Fotos/2026/12"));
        let message = journal.note(problem(Problem::TargetMissing, true)).unwrap().message(Lang::En);
        assert_eq!(message.title, "Couldn't sort in");
        assert_eq!(message.body, "“Karte” not sorted in: target folder can't be reached.");
        assert_eq!(message.folder, None, "a click opens the settings");
    }

    #[test]
    fn tells_a_file_that_failed_once() {
        let mut journal = Journal::default();
        assert!(journal.note(kept(&["a", "b"])).is_some());
        assert!(journal.note(kept(&["a"])).is_none());
        assert!(journal.note(kept(&["a", "c"])).is_some());
        journal.keep_only(&[]);
        assert_eq!(journal.status(Lang::En), "Waiting for new photos");
    }
}
