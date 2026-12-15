//! The package settings (`LIKES_*`).

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use laravel::config::Section;
use package_toolkit_for_rust_laravel::config::{ConfigError, ensure_one_of};

use crate::trending::Window;

/// The package's settings, read from the environment (the PHP twin's `config/likes.php`).
///
/// Settings the PHP twin keeps in the config file without an env variable read `LIKES_<KEY>`
/// here; hosts may also change them in code with `config.section_mut::<LikesConfig>()`. Every
/// value is checked when the application boots, so a typo stops the boot instead of quietly
/// falling back.
#[derive(Clone, Debug, Section)]
pub struct LikesConfig {
    /// Run the package migration (`LIKES_RUN_MIGRATIONS`); off when the host copies it.
    #[env("LIKES_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The likes table (`LIKES_TABLE`). Table names are compile-time in Laravel Rust, so only
    /// `likes` is accepted.
    #[env("LIKES_TABLE", default = "likes")]
    pub table: String,

    /// The key type of the actor and likeable columns (`LIKES_KEY_TYPE`): `bigint`, `uuid` or
    /// `ulid`. It must be the type this build stores: `uuid` and `ulid` need the `uuid-keys` /
    /// `ulid-keys` feature.
    #[env("LIKES_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// The likes table's own key type (`LIKES_PRIMARY_KEY_TYPE`): `bigint`, `ulid` or `uuid`.
    /// It must name the type the crate was built with (the `ulid-ids` / `uuid-ids` features).
    #[env("LIKES_PRIMARY_KEY_TYPE", default = "bigint")]
    pub primary_key_type: String,

    /// The allowed reaction types, in preference order (`LIKES_REACTIONS`, a comma list).
    #[env("LIKES_REACTIONS", default = "like")]
    pub reactions: Reactions,

    /// The reaction used when none is given (`LIKES_DEFAULT_REACTION`); one of `reactions`.
    #[env("LIKES_DEFAULT_REACTION", default = "like")]
    pub default_reaction: String,

    /// Per-reaction ranking weights (`LIKES_WEIGHTS`, such as `like:1,love:4`); none by default,
    /// so every reaction weighs the same and the score is the like count.
    #[env("LIKES_WEIGHTS", default = "")]
    pub weights: Weights,

    /// The weight of a reaction `weights` doesn't list (`LIKES_DEFAULT_WEIGHT`).
    #[env("LIKES_DEFAULT_WEIGHT", default = 1.0)]
    pub default_weight: f64,

    /// The trending recency window (`LIKES_TRENDING_WINDOW`, such as `7 days`).
    #[env("LIKES_TRENDING_WINDOW", default = "7 days")]
    pub trending_window: Window,

    /// How much a like inside the window outweighs an older one
    /// (`LIKES_TRENDING_RECENT_MULTIPLIER`).
    #[env("LIKES_TRENDING_RECENT_MULTIPLIER", default = 3.0)]
    pub trending_recent_multiplier: f64,

    /// Raw trending SQL per database driver (`LIKES_TRENDING_DRIVER_EXPRESSIONS`, a JSON object
    /// keyed by the PHP driver names `sqlite`, `pgsql`, `mysql`, `mariadb`). Used verbatim; every
    /// `?` is the window cut-off. Trusted as far as the host's own config is.
    #[env("LIKES_TRENDING_DRIVER_EXPRESSIONS", default = "")]
    pub trending_driver_expressions: DriverExpressions,

    /// Broadcast `Liked`, `Unliked` and `ReactionChanged` (`LIKES_BROADCAST`).
    #[env("LIKES_BROADCAST", default = false)]
    pub broadcast: bool,

    /// The channel prefix (`LIKES_BROADCAST_CHANNEL_PREFIX`): `{prefix}.{morph}.{id}`.
    #[env("LIKES_BROADCAST_CHANNEL_PREFIX", default = "likes")]
    pub broadcast_channel_prefix: String,

    /// The channel type (`LIKES_BROADCAST_CHANNEL_TYPE`): `private`, `public` or `presence`.
    #[env("LIKES_BROADCAST_CHANNEL_TYPE", default = "private")]
    pub broadcast_channel_type: ChannelType,
}

/// The `likes.type` column's length.
const MAX_REACTION_LENGTH: usize = 64;

/// The channel prefix's limit: a channel name holds at most 200 bytes with its `presence-`
/// prefix, and the morph and key still need room.
const MAX_CHANNEL_PREFIX: usize = 100;

const NUMBER_RANGE: &str = "expected a number between -9999999999 and 9999999999 (the scores' DECIMAL(20,10))";

/// Whether the scores' `DECIMAL(20,10)` holds `value`.
fn storable(value: f64) -> bool {
    value.is_finite() && value.abs() < 1e10
}

/// The key type this build stores in `likes.id`.
pub(crate) const COMPILED_PRIMARY_KEY_TYPE: &str = if cfg!(feature = "ulid-ids") {
    "ulid"
} else if cfg!(feature = "uuid-ids") {
    "uuid"
} else {
    "bigint"
};

impl LikesConfig {
    /// The settings of the running application; the defaults outside one (a plain `#[test]`, a
    /// task spawned without the context), never a panic.
    pub fn current() -> Self {
        if package_toolkit_for_rust_laravel::app::is_running() {
            laravel::config().section::<Self>().clone()
        } else {
            Self::default()
        }
    }

    /// Checks the settings together, as the PHP twin's strict readers do one by one.
    ///
    /// # Errors
    ///
    /// The first problem: a table other than `likes`, an unsupported key type, a primary key
    /// type the crate wasn't built with, a default reaction outside the list, or a weight or
    /// multiplier that isn't a finite number.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !matches!(self.table.trim(), "" | "likes") {
            return Err(ConfigError::invalid(
                "likes.table",
                &self.table,
                "expected likes (table names are fixed at compile time in Laravel Rust)",
            ));
        }
        let keys = or_bigint(&self.key_type);
        ensure_one_of("likes.key_type", keys, &["bigint", "ulid", "uuid"])?;
        if keys != crate::keys::key_type() {
            return Err(ConfigError::invalid(
                "likes.key_type",
                &self.key_type,
                format!(
                    "expected {}, the type this build stores (enable the `uuid-keys` or `ulid-keys` feature for another)",
                    crate::keys::key_type()
                ),
            ));
        }
        let primary = or_bigint(&self.primary_key_type);
        ensure_one_of("likes.primary_key_type", primary, &["bigint", "ulid", "uuid"])?;
        if primary != COMPILED_PRIMARY_KEY_TYPE {
            return Err(ConfigError::invalid(
                "likes.primary_key_type",
                &self.primary_key_type,
                format!(
                    "expected {COMPILED_PRIMARY_KEY_TYPE}, the type this build stores (enable the `ulid-ids` or `uuid-ids` feature for another)"
                ),
            ));
        }
        if !self.reactions.contains(self.default_reaction()) {
            return Err(ConfigError::invalid(
                "likes.default_reaction",
                &self.default_reaction,
                format!("expected one of the reactions [{}]", self.reactions.0.join(", ")),
            ));
        }
        if let Some(long) = self
            .reactions
            .0
            .iter()
            .find(|reaction| reaction.chars().count() > MAX_REACTION_LENGTH)
        {
            return Err(ConfigError::invalid(
                "likes.reactions",
                long,
                format!("expected reaction types of at most {MAX_REACTION_LENGTH} characters (the `type` column)"),
            ));
        }
        if let Some((reaction, weight)) = self.weights.0.iter().find(|(_, weight)| !storable(*weight)) {
            return Err(ConfigError::invalid(
                format!("likes.weights.{reaction}"),
                weight,
                NUMBER_RANGE,
            ));
        }
        if !storable(self.default_weight) {
            return Err(ConfigError::invalid(
                "likes.default_weight",
                self.default_weight,
                NUMBER_RANGE,
            ));
        }
        if !storable(self.trending_recent_multiplier) {
            return Err(ConfigError::invalid(
                "likes.trending.recent_multiplier",
                self.trending_recent_multiplier,
                NUMBER_RANGE,
            ));
        }
        let prefix = self.channel_prefix();
        if prefix.len() > MAX_CHANNEL_PREFIX
            || !prefix
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-=@,.;".contains(&byte))
        {
            return Err(ConfigError::invalid(
                "likes.broadcast.channel_prefix",
                &self.broadcast_channel_prefix,
                format!(
                    "expected ASCII letters, digits or _ - = @ , . ; and at most {MAX_CHANNEL_PREFIX} bytes (a broadcast channel name)"
                ),
            ));
        }
        Ok(())
    }

    /// The default reaction; blank reads as `like`, as an absent setting does.
    pub fn default_reaction(&self) -> &str {
        match self.default_reaction.trim() {
            "" => "like",
            reaction => reaction,
        }
    }

    /// The channel prefix; blank reads as `likes`.
    pub fn channel_prefix(&self) -> &str {
        match self.broadcast_channel_prefix.trim() {
            "" => "likes",
            prefix => prefix,
        }
    }

    /// The trending SQL the host wrote for `driver` (a PHP driver name), if any.
    pub fn driver_expression(&self, driver: &str) -> Option<&str> {
        self.trending_driver_expressions.0.get(driver).map(String::as_str)
    }
}

fn or_bigint(value: &str) -> &str {
    match value.trim() {
        "" => "bigint",
        value => value,
    }
}

/// The reaction allowlist, in preference order. Never empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reactions(pub Vec<String>);

impl Reactions {
    /// Whether `reaction` is allowed.
    pub fn contains(&self, reaction: &str) -> bool {
        self.0.iter().any(|allowed| allowed == reaction)
    }
}

impl FromStr for Reactions {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        // Blank is not set: the single `like` reaction, as an absent setting.
        if value.trim().is_empty() {
            return Ok(Self(vec!["like".to_owned()]));
        }
        let mut types = Vec::new();
        for reaction in value.split(',') {
            let reaction = reaction.trim();
            if reaction.is_empty() {
                return Err(format!("expected a non-empty list of reaction types, got [{value}]"));
            }
            if !types.iter().any(|known| known == reaction) {
                types.push(reaction.to_owned());
            }
        }
        Ok(Self(types))
    }
}

impl fmt::Display for Reactions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0.join(","))
    }
}

/// Per-reaction ranking weights, in the order they were written.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Weights(pub Vec<(String, f64)>);

impl FromStr for Weights {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut weights: Vec<(String, f64)> = Vec::new();
        if value.trim().is_empty() {
            return Ok(Self(weights));
        }
        for pair in value.split(',') {
            let invalid = || format!("expected a map of reaction type => number (like:1,love:4), got [{value}]");
            let (reaction, weight) = pair.split_once(':').ok_or_else(invalid)?;
            let reaction = reaction.trim();
            let weight: f64 = weight.trim().parse().map_err(|_| invalid())?;
            if reaction.is_empty() || !weight.is_finite() {
                return Err(invalid());
            }
            match weights.iter_mut().find(|(known, _)| known == reaction) {
                Some(entry) => entry.1 = weight,
                None => weights.push((reaction.to_owned(), weight)),
            }
        }
        Ok(Self(weights))
    }
}

impl fmt::Display for Weights {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pairs: Vec<String> = self
            .0
            .iter()
            .map(|(reaction, weight)| format!("{reaction}:{weight}"))
            .collect();
        formatter.write_str(&pairs.join(","))
    }
}

/// The host's raw trending SQL per driver.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DriverExpressions(pub BTreeMap<String, String>);

impl FromStr for DriverExpressions {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.trim().is_empty() {
            return Ok(Self::default());
        }
        let invalid = || format!("expected a JSON object of driver => SQL expression, got [{value}]");
        let parsed: serde_json::Map<String, serde_json::Value> = serde_json::from_str(value).map_err(|_| invalid())?;
        let mut expressions = BTreeMap::new();
        for (driver, expression) in parsed {
            match expression {
                serde_json::Value::Null => {}
                serde_json::Value::String(sql) if sql.trim().is_empty() => {}
                serde_json::Value::String(sql) => {
                    expressions.insert(driver, sql);
                }
                _ => return Err(invalid()),
            }
        }
        Ok(Self(expressions))
    }
}

impl fmt::Display for DriverExpressions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return Ok(());
        }
        let json = serde_json::to_string(&self.0).map_err(|_| fmt::Error)?;
        formatter.write_str(&json)
    }
}

/// The broadcast channel type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChannelType {
    /// `private-…`: subscriptions need authorization.
    #[default]
    Private,
    /// Anyone may subscribe.
    Public,
    /// `presence-…`: authorized, with members.
    Presence,
}

impl FromStr for ChannelType {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "" | "private" => Ok(Self::Private),
            "public" => Ok(Self::Public),
            "presence" => Ok(Self::Presence),
            other => Err(format!("expected one of [private, public, presence], got [{other}]")),
        }
    }
}

impl fmt::Display for ChannelType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Private => "private",
            Self::Public => "public",
            Self::Presence => "presence",
        })
    }
}

macro_rules! defaults {
    ($($type:ty),*) => {$(
        impl From<&str> for $type {
            /// A default written in code.
            ///
            /// # Panics
            ///
            /// Panics on an invalid default: a bug in the package.
            fn from(value: &str) -> Self {
                match value.parse() {
                    Ok(parsed) => parsed,
                    Err(error) => panic!("the default `{value}` is invalid: {error}"),
                }
            }
        }
    )*};
}

defaults!(Reactions, Weights, DriverExpressions, ChannelType);
