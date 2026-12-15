//! Inputs and outputs of the API (the PHP DTOs).

use std::collections::BTreeMap;

use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use crate::error::{LikesError, Result};
use crate::keys::{self, HostKey};
use crate::reactions;

/// A checked write: who, on what, with which allowed reaction (the PHP `LikeData`). Only
/// [`LikeData::new`] builds one, so every write the actions take is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LikeData {
    pub(crate) actor: ModelRef,
    pub(crate) likeable: ModelRef,
    pub(crate) reaction: String,
    actor_key: HostKey,
    likeable_key: HostKey,
}

impl LikeData {
    /// The write, with `reaction` (or the default) checked against the allowlist and both keys
    /// checked against the key columns.
    ///
    /// # Errors
    ///
    /// [`LikesError::InvalidReactionType`] or [`LikesError::UnsupportedKey`].
    pub fn new(actor: ModelRef, likeable: ModelRef, reaction: Option<&str>) -> Result<Self> {
        let actor_key = key(&actor)?;
        let likeable_key = key(&likeable)?;
        Ok(Self {
            actor: ModelRef::new(actor.kind, keys::to_ref(&actor_key)),
            likeable: ModelRef::new(likeable.kind, keys::to_ref(&likeable_key)),
            reaction: reactions::resolve(reaction)?,
            actor_key,
            likeable_key,
        })
    }

    /// Who reacts.
    pub fn actor(&self) -> &ModelRef {
        &self.actor
    }

    /// What they react to.
    pub fn likeable(&self) -> &ModelRef {
        &self.likeable
    }

    /// The reaction type, resolved against `LIKES_REACTIONS`.
    pub fn reaction(&self) -> &str {
        &self.reaction
    }

    pub(crate) fn actor_key(&self) -> HostKey {
        self.actor_key
    }

    pub(crate) fn likeable_key(&self) -> HostKey {
        self.likeable_key
    }
}

/// The key of a reference as the actor and likeable columns store it (`LIKES_KEY_TYPE`): a
/// canonical integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys` feature.
pub(crate) fn key(reference: &ModelRef) -> Result<HostKey> {
    keys::parse(&reference.id).ok_or_else(|| LikesError::UnsupportedKey(reference.clone()))
}

/// `reference` with its key in the stored, canonical form (`"5"` → `5`, an upper-case UUID →
/// lower case), so it equals the reference a row reads back as.
pub(crate) fn canonical(reference: &ModelRef) -> Result<ModelRef> {
    Ok(ModelRef::new(reference.kind.clone(), keys::to_ref(&key(reference)?)))
}

/// One write through the API: a like, unlike, toggle, react or "has" check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LikeRequest {
    /// Who reacts; `None` asks the actor resolver (the authenticated actor).
    pub actor: Option<ModelRef>,
    /// What they react to.
    pub likeable: ModelRef,
    /// The reaction type; `None` is the default.
    pub reaction: Option<String>,
}

impl LikeRequest {
    /// A request on `likeable` as the resolved actor with the default reaction.
    pub fn new(likeable: ModelRef) -> Self {
        Self {
            actor: None,
            likeable,
            reaction: None,
        }
    }

    /// As `actor`.
    #[must_use]
    pub fn actor(mut self, actor: ModelRef) -> Self {
        self.actor = Some(actor);
        self
    }

    /// With the reaction `reaction`.
    #[must_use]
    pub fn reaction(mut self, reaction: impl Into<String>) -> Self {
        self.reaction = Some(reaction.into());
        self
    }
}

/// A bulk write: one actor, many likeables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkLikeRequest {
    /// Who reacts; `None` asks the actor resolver.
    pub actor: Option<ModelRef>,
    /// What they react to, in order.
    pub likeables: Vec<ModelRef>,
    /// The reaction type; `None` is the default.
    pub reaction: Option<String>,
}

impl BulkLikeRequest {
    /// A bulk request on `likeables` as the resolved actor with the default reaction.
    pub fn new(likeables: impl IntoIterator<Item = ModelRef>) -> Self {
        Self {
            actor: None,
            likeables: likeables.into_iter().collect(),
            reaction: None,
        }
    }

    /// As `actor`.
    #[must_use]
    pub fn actor(mut self, actor: ModelRef) -> Self {
        self.actor = Some(actor);
        self
    }

    /// With the reaction `reaction`.
    #[must_use]
    pub fn reaction(mut self, reaction: impl Into<String>) -> Self {
        self.reaction = Some(reaction.into());
        self
    }
}

/// The reactions on one likeable: per-type counts, the total, the most-used ("top") type and
/// the viewer's reaction (the PHP `ReactionSummary`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReactionSummary {
    /// Active reactions per type, ordered by type.
    pub counts: BTreeMap<String, u64>,
    /// Every active reaction.
    pub total: u64,
    /// The most-used type; a tie goes to the earliest configured type.
    pub top: Option<String>,
    /// The viewer's reaction (the first configured one when they hold several).
    pub viewer_reaction: Option<String>,
}

impl ReactionSummary {
    /// How many reactions of `reaction` there are.
    pub fn count_for(&self, reaction: &str) -> u64 {
        self.counts.get(reaction).copied().unwrap_or(0)
    }

    /// Whether anyone reacted with `reaction`.
    pub fn has(&self, reaction: &str) -> bool {
        self.count_for(reaction) > 0
    }

    /// The PHP `toArray()` shape: `{total, counts, top, viewer}`, with empty counts as `[]`.
    pub fn to_array(&self) -> Value {
        json!({
            "total": self.total,
            "counts": php_map(&self.counts),
            "top": self.top,
            "viewer": self.viewer_reaction,
        })
    }
}

impl Serialize for ReactionSummary {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.to_array().serialize(serializer)
    }
}

/// A viewer's state on one likeable (the PHP `withLikedState()` columns).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct LikedState {
    /// Whether the viewer actively reacted.
    pub is_liked: bool,
    /// The viewer's reaction (the first configured one when they hold several).
    pub liked_reaction: Option<String>,
}

/// A map as PHP's `json_encode` writes an array: `[]` when empty, an object otherwise.
pub(crate) fn php_map(map: &BTreeMap<String, u64>) -> Value {
    if map.is_empty() {
        Value::Array(Vec::new())
    } else {
        json!(map)
    }
}
