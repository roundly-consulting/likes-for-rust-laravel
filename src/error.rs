//! The package's errors (the PHP `LikesException` family).

use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::reference::ModelRef;

/// Everything the package can fail with.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
pub enum LikesError {
    /// A reaction type outside `LIKES_REACTIONS` (the PHP `InvalidReactionTypeException`).
    #[error("The reaction type [{reaction}] is not allowed. Allowed types: [{}].", .allowed.join(", "))]
    #[status(422)]
    InvalidReactionType {
        /// The refused type.
        reaction: String,
        /// The configured types.
        allowed: Vec<String>,
    },

    /// A write had no actor: none was given and the resolver found none (the PHP
    /// `NoAuthenticatedActorException`).
    #[error(
        "No actor could be resolved. Authenticate a user (set_actor) or pass an actor explicitly via likes_as(&model)."
    )]
    #[status(401)]
    NoAuthenticatedActor,

    /// A model reference whose key this build can't store (`LIKES_KEY_TYPE`): a non-canonical
    /// integer such as `"05"`, or the wrong key type.
    #[error("The model [{}] has the key [{}], which the likes columns can't hold (LIKES_KEY_TYPE={}).", .0.kind, .0.id, crate::keys::key_type())]
    #[status(422)]
    UnsupportedKey(ModelRef),

    /// The configuration is invalid.
    #[error("{0}")]
    InvalidConfiguration(ConfigError),

    /// A database or framework failure.
    #[error("{0}")]
    Framework(laravel::Error),
}

impl From<laravel::Error> for LikesError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl From<ConfigError> for LikesError {
    fn from(error: ConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl LikesError {
    /// The error as it is, when a framework error wraps one.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        error.downcast_ref::<Self>().cloned().unwrap_or(Self::Framework(error))
    }
}

/// The package's result.
pub type Result<T, E = LikesError> = std::result::Result<T, E>;
