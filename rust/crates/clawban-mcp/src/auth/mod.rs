//! Who shows which token. There is one main token, new at every launch and written to `mcp.json`; and one for each Rex
//! pane, which opens only what that pane's agent may do.

use std::fmt;
use std::hint::black_box;

use clawban_domain::ids::RexBlockId;
use clawban_domain::secrets::Redacted;
use clawban_engine::for_mcp::TokenOwner;
use clawban_engine::tokens::{self, Tokens};

/// The agent a pane's token belongs to, and the pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneCaller {
    pub owner: TokenOwner,
    pub block: RexBlockId,
}

/// Knows the tokens of the panes: the engine's store, which also makes them.
pub trait PaneKeys: Send + Sync {
    fn whose(&self, token: &str) -> tokens::Bearer;
}

impl PaneKeys for Tokens {
    fn whose(&self, token: &str) -> tokens::Bearer {
        Self::whose(self, token)
    }
}

/// There are no panes with a token.
#[derive(Clone, Copy, Debug)]
pub struct NoPanes;

impl PaneKeys for NoPanes {
    fn whose(&self, _: &str) -> tokens::Bearer {
        tokens::Bearer::Nobody
    }
}

/// Whose request it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bearer {
    /// Whoever can read `mcp.json`: the user's own agents, and every agent in T3.
    Main,
    Pane(PaneCaller),
}

/// Why a token opens nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("Agent token activation pending; retry shortly.")]
    NotYet,
    #[error("Missing or wrong bearer token.")]
    Nobody,
}

/// The system had no randomness to give.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the system gave no random bytes")]
pub struct NoRandomness;

/// `N` bytes nobody can guess.
pub(crate) fn random<const N: usize>() -> Result<[u8; N], NoRandomness> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| NoRandomness)?;
    Ok(bytes)
}

/// The token of this launch.
pub struct MainToken(Redacted<String>);

impl MainToken {
    pub(crate) fn random() -> Result<Self, NoRandomness> {
        let bytes: [u8; 32] = random()?;
        let text = bytes.iter().map(|b| format!("{b:02x}")).collect();
        Ok(Self(Redacted::new(text)))
    }

    pub(crate) fn expose(&self) -> &str {
        self.0.expose()
    }

    /// Whose request it is that shows `token`. A pane's token never counts as the main one.
    pub(crate) fn check(
        &self,
        token: Option<&str>,
        panes: &dyn PaneKeys,
    ) -> Result<Bearer, AuthError> {
        let token = token.ok_or(AuthError::Nobody)?;
        if is_same(token, self.expose()) {
            return Ok(Bearer::Main);
        }
        match panes.whose(token) {
            tokens::Bearer::Pane { owner, block } => Ok(Bearer::Pane(PaneCaller { owner, block })),
            tokens::Bearer::NotYet => Err(AuthError::NotYet),
            tokens::Bearer::Nobody => Err(AuthError::Nobody),
        }
    }
}

impl fmt::Debug for MainToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MainToken")
    }
}

/// Whether the texts are the same, in a time that says only how long they are.
fn is_same(a: &str, b: &str) -> bool {
    let differs = a
        .bytes()
        .zip(b.bytes())
        .fold(0, |all, (a, b)| black_box(all | (a ^ b)));
    a.len() == b.len() && differs == 0
}

#[cfg(test)]
mod tests {
    use clawban_domain::ids::BoardId;
    use clawban_engine::for_mcp::PaneRole;

    use super::*;

    struct OnePane;

    impl PaneKeys for OnePane {
        fn whose(&self, token: &str) -> tokens::Bearer {
            let PaneCaller { owner, block } = pane();
            match token {
                "pane" => tokens::Bearer::Pane { owner, block },
                "soon" => tokens::Bearer::NotYet,
                _ => tokens::Bearer::Nobody,
            }
        }
    }

    fn pane() -> PaneCaller {
        PaneCaller {
            owner: TokenOwner {
                role: PaneRole::Card,
                board: BoardId::from_bytes([1; 16]),
                card: None,
                agent: "cb_1".into(),
            },
            block: "block:1".into(),
        }
    }

    #[test]
    fn a_token_is_compared_as_a_whole() {
        assert!(is_same("Bearer abc123", "Bearer abc123"));
        for other in ["Bearer abc124", "Bearer abc12", "Bearer abc1234", ""] {
            assert!(!is_same("Bearer abc123", other), "{other}");
        }
    }

    #[test]
    fn each_token_opens_what_it_is_for() {
        let main = MainToken::random().unwrap();
        assert_eq!(main.expose().len(), 64);
        assert_ne!(main.expose(), MainToken::random().unwrap().expose());
        let check = |token| main.check(token, &OnePane);
        assert_eq!(check(Some(main.expose())), Ok(Bearer::Main));
        assert_eq!(check(Some("pane")), Ok(Bearer::Pane(pane())));
        assert_eq!(check(Some("soon")), Err(AuthError::NotYet));
        assert_eq!(check(Some(&main.expose()[1..])), Err(AuthError::Nobody));
        assert_eq!(check(None), Err(AuthError::Nobody));
        assert!(!format!("{main:?}").contains(main.expose()));
    }
}
