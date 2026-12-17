//! The actor and likeable key type (the PHP twin's `likes.key_type`), chosen at build time
//! because a model's field types can't follow runtime config.

use package_toolkit_for_rust_laravel::reference::RefKey;
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
use package_toolkit_for_rust_laravel::reference::parse_int_key;

#[cfg(all(feature = "ulid-keys", feature = "uuid-keys"))]
compile_error!("enable one of the `ulid-keys` and `uuid-keys` features, not both");

/// An actor's or likeable's key as the `actor_id` / `likeable_id` columns store it: an integer,
/// or a ULID / UUID with the `ulid-keys` / `uuid-keys` feature (`LIKES_KEY_TYPE`).
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
pub type HostKey = i64;
/// An actor's or likeable's key (the `ulid-keys` feature), bound and stored lower case as PHP's
/// `HasUlids` writes it.
#[cfg(feature = "ulid-keys")]
pub type HostKey = laravel::str::Ulid;
/// An actor's or likeable's key (the `uuid-keys` feature).
#[cfg(feature = "uuid-keys")]
pub type HostKey = laravel::str::Uuid;

/// The actor and likeable key type this build stores: `bigint`, `ulid` or `uuid`.
#[must_use]
pub const fn key_type() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ulid"
    } else if cfg!(feature = "uuid-keys") {
        "uuid"
    } else {
        "bigint"
    }
}

/// `key` as this build's host key, when it is one. An integer key must be canonical: `"05"`,
/// `"+5"` and `" 5"` are refused, so one row never answers to several spellings.
#[must_use]
pub(crate) fn parse(key: &RefKey) -> Option<HostKey> {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        match key {
            RefKey::Int(id) => Some(*id),
            RefKey::String(id) => parse_int_key(id),
        }
    }
    // One case, upper or lower, never mixed: a row answers to two spellings at most.
    #[cfg(feature = "ulid-keys")]
    {
        match key {
            RefKey::Int(_) => None,
            RefKey::String(id) => package_toolkit_for_rust_laravel::ulid::parse_one_case(id),
        }
    }
    #[cfg(feature = "uuid-keys")]
    {
        match key {
            RefKey::Int(_) => None,
            RefKey::String(id) => id.parse().ok(),
        }
    }
}

/// A stored key as the reference key a [`ModelRef`](crate::ModelRef) carries.
#[must_use]
#[allow(clippy::trivially_copy_pass_by_ref)] // `Copy` only in the default (integer) build
pub(crate) fn to_ref(id: &HostKey) -> RefKey {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        RefKey::Int(*id)
    }
    #[cfg(any(feature = "ulid-keys", feature = "uuid-keys"))]
    {
        RefKey::String(id.to_string())
    }
}

/// A random key for a factory row.
pub(crate) fn random(fake: &mut laravel::model::Faker) -> HostKey {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        fake.number(1_i64..=1_000_000)
    }
    #[cfg(feature = "ulid-keys")]
    {
        fake.ulid()
    }
    #[cfg(feature = "uuid-keys")]
    {
        let _ = fake;
        laravel::str::uuid()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    #[test]
    fn integer_keys_must_be_canonical() {
        assert_eq!(parse(&RefKey::Int(7)), Some(7));
        assert_eq!(parse(&RefKey::String("5".into())), Some(5));
        for spelling in ["05", "+5", " 5", "5 ", "-5", "", "abc", "99999999999999999999"] {
            assert_eq!(parse(&RefKey::String(spelling.into())), None, "{spelling:?}");
        }
        assert_eq!(to_ref(&9), RefKey::Int(9));
        assert_eq!(key_type(), "bigint");
    }

    #[cfg(any(feature = "ulid-keys", feature = "uuid-keys"))]
    #[test]
    fn string_keys_round_trip() {
        let key = if key_type() == "uuid" {
            "0193b6a2-6f1e-7c3a-9d2b-4c5e6f708192"
        } else {
            "01HZY3M5Q8V2N4K6R9T0W1X2Y3"
        };
        let parsed = parse(&RefKey::String(key.into()));
        assert!(parsed.is_some());
        assert_eq!(parse(&RefKey::Int(5)), None);
        assert_eq!(parse(&RefKey::String("5".into())), None);
    }
}
