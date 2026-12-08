//! Display names typed by the organiser (tournament, teams), parsed once at the
//! boundary so the aggregates only ever see clean, bounded names.

/// Longest accepted name, in characters.
pub const MAX_NAME_CHARS: usize = 60;

/// A non-empty name of at most [`MAX_NAME_CHARS`] characters, with surrounding
/// whitespace trimmed and inner runs of whitespace collapsed to one space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(String);

/// Why a typed name was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    /// Nothing but whitespace.
    #[error("nom vide")]
    Empty,
    /// Longer than [`MAX_NAME_CHARS`].
    #[error("nom trop long : {MAX_NAME_CHARS} caractères au plus")]
    TooLong,
}

impl Name {
    /// Normalise and check a typed name.
    ///
    /// # Errors
    /// [`NameError`] when the name is empty or too long once normalised.
    pub fn parse(raw: impl AsRef<str>) -> Result<Self, NameError> {
        let collapsed = collapse_whitespace(raw.as_ref());
        if collapsed.is_empty() {
            return Err(NameError::Empty);
        }
        if collapsed.chars().count() > MAX_NAME_CHARS {
            return Err(NameError::TooLong);
        }
        Ok(Self(collapsed))
    }

    /// The normalised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Key under which two names count as the same team name.
    #[must_use]
    pub fn key(&self) -> String {
        name_key(&self.0)
    }
}

impl From<Name> for String {
    fn from(name: Name) -> Self {
        name.0
    }
}

/// Comparison key of a stored name: whitespace collapsed, case ignored. Works on
/// raw strings because names recorded before [`Name`] existed are not normalised.
#[must_use]
pub fn name_key(raw: &str) -> String {
    collapse_whitespace(raw).to_lowercase()
}

/// First name of a batch that is already taken, by `existing` names or by an
/// earlier name of the same batch: lets an import be refused before any team
/// is registered.
#[must_use]
pub fn first_taken_name<'batch>(
    existing: &[String],
    batch: &'batch [Name],
) -> Option<&'batch Name> {
    let mut taken: std::collections::HashSet<String> =
        existing.iter().map(|name| name_key(name)).collect();
    batch.iter().find(|name| !taken.insert(name.key()))
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_collapses_inner_whitespace() {
        let name = Name::parse("  Les   Fous \t du  Volant ").expect("valid");

        assert_eq!(name.as_str(), "Les Fous du Volant");
    }

    #[test]
    fn refuses_a_blank_name() {
        assert_eq!(Name::parse(" \t "), Err(NameError::Empty));
    }

    #[test]
    fn accepts_exactly_the_maximum_length() {
        let longest = "é".repeat(MAX_NAME_CHARS);

        assert_eq!(Name::parse(&longest).map(String::from), Ok(longest));
    }

    #[test]
    fn refuses_one_character_over_the_maximum() {
        assert_eq!(
            Name::parse("é".repeat(MAX_NAME_CHARS + 1)),
            Err(NameError::TooLong)
        );
    }

    fn names(raw: &[&str]) -> Vec<Name> {
        raw.iter()
            .map(|name| Name::parse(name).expect("valid"))
            .collect()
    }

    #[test]
    fn a_batch_of_new_names_has_nothing_taken() {
        let batch = names(&["Echo", "Foxtrot"]);

        assert_eq!(first_taken_name(&["Alpha".into()], &batch), None);
    }

    #[test]
    fn a_batch_name_matching_an_existing_team_is_taken() {
        let batch = names(&["Echo", "alpha"]);

        assert_eq!(
            first_taken_name(&[" ALPHA ".into()], &batch),
            Some(&batch[1])
        );
    }

    #[test]
    fn a_name_repeated_within_the_batch_is_taken_at_its_second_occurrence() {
        let batch = names(&["Echo", "Foxtrot", "ECHO"]);

        assert_eq!(first_taken_name(&[], &batch), Some(&batch[2]));
    }

    #[test]
    fn names_differing_by_case_and_spacing_share_a_key() {
        let typed = Name::parse("Les Fous").expect("valid");

        assert_eq!(typed.key(), name_key(" les   FOUS "));
    }
}
