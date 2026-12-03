//! Which coding agent a figure belongs to.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderId {
    Claude,
    Codex,
}

impl ProviderId {
    /// Display order everywhere: widget columns, tray icons, settings rows.
    pub const ALL: [ProviderId; 2] = [ProviderId::Claude, ProviderId::Codex];

    /// Stable identifier for shell objects such as tray icons.
    pub fn key(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    /// Product names. They are proper nouns, identical in every language, so
    /// they live here rather than in the per-language wording tables.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    /// Default menu bar prefix, until the user sets their own. Two letters
    /// keeps a pair narrow enough for a menu bar shared with a camera notch.
    pub fn default_prefix(self) -> &'static str {
        match self {
            Self::Claude => "CC",
            Self::Codex => "CX",
        }
    }

    /// Strip drawn under the number in the Windows tray icon, where there is no
    /// room for a tag. Chosen away from the green, amber and red the number
    /// itself uses.
    pub fn accent(self) -> [u8; 3] {
        match self {
            Self::Claude => [0xd9, 0x77, 0x57],
            Self::Codex => [0x60, 0xa5, 0xfa],
        }
    }

    /// Whether the app can convert this provider's tokens to money. Codex has
    /// no price table: the user is on a subscription and no published rates
    /// were supplied, so its figures stay in tokens rather than a guessed cost.
    pub fn priced(self) -> bool {
        match self {
            Self::Claude => true,
            Self::Codex => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialized_names_match_the_frontend_keys() {
        assert_eq!(
            serde_json::to_string(&ProviderId::ALL).unwrap(),
            r#"["claude","codex"]"#
        );
    }

    #[test]
    fn tags_and_accents_tell_providers_apart() {
        assert_ne!(
            ProviderId::Claude.default_prefix(),
            ProviderId::Codex.default_prefix()
        );
        assert_ne!(ProviderId::Claude.accent(), ProviderId::Codex.accent());
    }
}
