//! Likes and reactions for Laravel Rust models: race-safe toggles, typed reactions with
//! one-reaction switching, per-type summaries, weighted and trending ranking, and opt-in
//! broadcasts. The twin of `likes-for-laravel`, sharing its table and wire formats.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`likes()`], [`likes_as`] and [`likes_for`]: the facade stand-ins, resolving the
//!   [`LikesApi`] contract from the container (a test can swap in [`LikesFake`]);
//! - [`LikesManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Host models opt in with one line each, [`GivesLikes`] for actors and [`HasLikes`] for
//! likeables; [`scopes`] puts likes into the host's own queries.
//!
//! ```ignore
//! Application::configure().with_providers(|providers| {
//!     providers.add(likes_for_rust_laravel::LikesServiceProvider);
//! });
//!
//! impl GivesLikes for User {}
//! impl HasLikes for Post {}
//!
//! user.like(&post, None).await?;
//! let summary = post.reaction_summary(Some(ModelRef::of(&user))).await?;
//! ```

pub mod actions;
mod actor;
mod config;
mod contract;
pub mod data;
mod error;
mod events;
mod fake;
mod handle;
mod keys;
mod manager;
mod models;
mod provider;
mod reactions;
mod reads;
mod resources;
mod rows;
pub mod scopes;
mod traits;
mod trending;

pub use actor::{ContextActor, ResolveActor, clear_actor, set_actor};
pub use config::{ChannelType, DriverExpressions, LikesConfig, Reactions, Weights};
pub use contract::LikesApi;
pub use data::{BulkLikeRequest, LikeData, LikeRequest, LikedState, ReactionSummary};
pub use error::{LikesError, Result};
pub use events::{Liked, ReactionChanged, Unliked};
pub use fake::{LikesFake, Operation, RecordedLike};
pub use handle::{LikeableLikes, PendingLike, like_counts, liked_states, likes, likes_as, likes_for};
pub use keys::{HostKey, key_type};
pub use manager::LikesManager;
pub use models::{Like, LikeFactory, LikeId};
pub use package_toolkit_for_rust_laravel::async_trait;
/// The host-model soft-delete hook a likeable implements for [`scopes::liked_items`].
pub use package_toolkit_for_rust_laravel::database::SoftDeletable;
pub use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
pub use provider::LikesServiceProvider;
pub use resources::LikeResource;
pub use traits::{GivesLikes, HasLikes};
pub use trending::Window;
