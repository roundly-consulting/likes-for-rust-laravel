//! The package's use cases. The manager calls them; call them directly when you need one
//! without the container. Each takes a checked [`LikeData`](crate::data::LikeData), so the actor
//! is already resolved and the reaction type already allowed.

mod add_like;
mod add_likes;
mod remove_like;
mod remove_likes;
mod switch_reaction;
mod toggle_like;

pub use add_like::AddLike;
pub use add_likes::AddLikes;
pub use remove_like::RemoveLike;
pub use remove_likes::RemoveLikes;
pub use switch_reaction::SwitchReaction;
pub use toggle_like::ToggleLike;
