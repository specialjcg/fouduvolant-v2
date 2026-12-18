//! One line of a pasted team list: `Équipe ; Joueur 1 ; Joueur 2`.

use crate::name::{Name, NameError};

const SEPARATORS: [char; 2] = [';', '\t'];

/// A team read from one pasted line; players are empty when not given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamLine {
    pub name: Name,
    pub player1: String,
    pub player2: String,
}

impl TeamLine {
    /// Split a line on `;` (or a tab, as pasted from a spreadsheet).
    ///
    /// # Errors
    /// [`NameError`] when the team name is empty or too long.
    pub fn parse(raw: &str) -> Result<Self, NameError> {
        let mut fields = raw.split(SEPARATORS).map(str::trim);
        let name = Name::parse(fields.next().unwrap_or_default())?;
        let mut next_player = || fields.next().unwrap_or_default().to_owned();
        let player1 = next_player();
        let player2 = next_player();
        Ok(Self {
            name,
            player1,
            player2,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_name_has_no_players() {
        let line = TeamLine::parse("Les Aigles").unwrap();

        assert_eq!(
            (line.name.as_str(), line.player1.as_str(), line.player2.as_str()),
            ("Les Aigles", "", "")
        );
    }

    #[test]
    fn players_follow_the_name_after_semicolons() {
        let line = TeamLine::parse(" Les Aigles ; Alice Martin ;Bob Durand ").unwrap();

        assert_eq!(
            (line.name.as_str(), line.player1.as_str(), line.player2.as_str()),
            ("Les Aigles", "Alice Martin", "Bob Durand")
        );
    }

    #[test]
    fn a_spreadsheet_paste_splits_on_tabs() {
        let line = TeamLine::parse("Les Aigles\tAlice\tBob").unwrap();

        assert_eq!((line.player1.as_str(), line.player2.as_str()), ("Alice", "Bob"));
    }

    #[test]
    fn a_single_player_leaves_the_second_empty() {
        let line = TeamLine::parse("Les Aigles; Alice").unwrap();

        assert_eq!((line.player1.as_str(), line.player2.as_str()), ("Alice", ""));
    }

    #[test]
    fn a_line_without_team_name_is_refused() {
        assert_eq!(TeamLine::parse(" ; Alice ; Bob"), Err(NameError::Empty));
    }
}
