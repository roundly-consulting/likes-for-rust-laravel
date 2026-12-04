use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::RemoveLike;
use crate::data::LikeData;
use crate::error::Result;

/// Unlikes many likeables as one actor (the PHP `UnlikeManyAction`): idempotent per likeable, an
/// [`Unliked`](crate::events::Unliked) per removed like.
#[derive(Debug, Clone, Copy, Default)]
pub struct RemoveLikes {
    unlike: RemoveLike,
}

impl RemoveLikes {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Unlikes each of `likeables` as `actor` with `reaction` (or the default).
    ///
    /// # Errors
    ///
    /// For a refused reaction type or key, and database failures.
    pub async fn execute(&self, actor: &ModelRef, likeables: &[ModelRef], reaction: Option<&str>) -> Result<()> {
        for likeable in likeables {
            let data = LikeData::new(actor.clone(), likeable.clone(), reaction)?;
            self.unlike.execute(&data).await?;
        }
        Ok(())
    }
}
