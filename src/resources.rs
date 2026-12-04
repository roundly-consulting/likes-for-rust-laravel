//! The API response shape (the PHP `LikeResource` and `HasLikes::toLikeArray()`).

use std::collections::BTreeMap;

use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use crate::data::{ReactionSummary, php_map};

/// A likeable's likes for an API response: `{count, viewer_state: {liked, reaction},
/// breakdown}`. No model or type name goes over the wire.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LikeResource {
    /// Every active reaction.
    pub count: u64,
    /// Whether the viewer reacted.
    pub liked: bool,
    /// The viewer's reaction.
    pub reaction: Option<String>,
    /// Active reactions per type (`[]` when there are none, as PHP writes it).
    pub breakdown: BTreeMap<String, u64>,
}

impl From<ReactionSummary> for LikeResource {
    fn from(summary: ReactionSummary) -> Self {
        Self {
            count: summary.total,
            liked: summary.viewer_reaction.is_some(),
            reaction: summary.viewer_reaction,
            breakdown: summary.counts,
        }
    }
}

impl LikeResource {
    /// The JSON shape.
    pub fn to_json(&self) -> Value {
        json!({
            "count": self.count,
            "viewer_state": {
                "liked": self.liked,
                "reaction": self.reaction,
            },
            "breakdown": php_map(&self.breakdown),
        })
    }
}

impl Serialize for LikeResource {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(serializer)
    }
}
