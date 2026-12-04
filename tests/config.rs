//! Settings: defaults, blank values, typos that stop the build or the boot.

mod common;

use likes_for_rust_laravel::{ChannelType, DriverExpressions, LikesConfig, Reactions, Weights, Window};

#[laravel::test]
async fn the_test_application_boots_with_the_defaults() {
    let app = common::create();
    app.boot().await.unwrap_or_else(|error| panic!("{error}"));
    let config = app.config().section::<LikesConfig>().clone();
    assert!(config.run_migrations);
    assert_eq!(config.reactions.0, ["like"]);
    assert_eq!(config.default_reaction(), "like");
    assert_eq!(config.weights.0.len(), 0);
    assert!((config.default_weight - 1.0).abs() < f64::EPSILON);
    assert_eq!(config.trending_window.to_string(), "7 days");
    assert!((config.trending_recent_multiplier - 3.0).abs() < f64::EPSILON);
    assert!(!config.broadcast);
    assert_eq!(config.channel_prefix(), "likes");
    assert_eq!(config.broadcast_channel_type, ChannelType::Private);
    assert_eq!(config.driver_expression("sqlite"), None);
}

#[laravel::test]
async fn blank_settings_read_as_their_defaults() {
    let app = common::configure_with(&[
        ("LIKES_TABLE", " "),
        ("LIKES_KEY_TYPE", ""),
        ("LIKES_REACTIONS", " "),
        ("LIKES_DEFAULT_REACTION", ""),
        ("LIKES_WEIGHTS", ""),
        ("LIKES_DEFAULT_WEIGHT", ""),
        ("LIKES_TRENDING_RECENT_MULTIPLIER", ""),
        ("LIKES_TRENDING_WINDOW", " "),
        ("LIKES_TRENDING_DRIVER_EXPRESSIONS", ""),
        ("LIKES_BROADCAST_CHANNEL_PREFIX", " "),
        ("LIKES_BROADCAST_CHANNEL_TYPE", " "),
    ])
    .create();
    app.boot().await.unwrap_or_else(|error| panic!("{error}"));
    let config = app.config().section::<LikesConfig>().clone();
    assert_eq!(config.reactions.0, ["like"]);
    assert_eq!(config.default_reaction(), "like");
    assert_eq!(config.trending_window.to_string(), "7 days");
    assert!((config.default_weight - 1.0).abs() < f64::EPSILON);
    assert!((config.trending_recent_multiplier - 3.0).abs() < f64::EPSILON);
    assert_eq!(config.channel_prefix(), "likes");
    assert_eq!(config.broadcast_channel_type, ChannelType::Private);
}

/// A key type this build doesn't store.
fn other_key_type() -> &'static str {
    if common::primary_key_type() == "bigint" {
        "ulid"
    } else {
        "bigint"
    }
}

#[laravel::test]
async fn a_blank_primary_key_type_reads_as_bigint() {
    let error = common::configure_with(&[("LIKES_PRIMARY_KEY_TYPE", " ")])
        .create()
        .boot()
        .await
        .err()
        .map(|error| error.to_string());
    if common::primary_key_type() == "bigint" {
        assert_eq!(error, None);
    } else {
        assert!(error.is_some_and(|error| error.contains("likes.primary_key_type")));
    }
}

#[laravel::test]
async fn an_inconsistent_setting_stops_the_boot() {
    for (key, value, named) in [
        ("LIKES_TABLE", "reactions", "likes.table"),
        ("LIKES_KEY_TYPE", "uuid", "likes.key_type"),
        ("LIKES_PRIMARY_KEY_TYPE", "snowflake", "likes.primary_key_type"),
        ("LIKES_PRIMARY_KEY_TYPE", other_key_type(), "likes.primary_key_type"),
        ("LIKES_DEFAULT_REACTION", "love", "likes.default_reaction"),
        ("LIKES_DEFAULT_WEIGHT", "NaN", "likes.default_weight"),
        (
            "LIKES_TRENDING_RECENT_MULTIPLIER",
            "inf",
            "likes.trending.recent_multiplier",
        ),
    ] {
        let error = common::configure_with(&[(key, value)])
            .create()
            .boot()
            .await
            .err()
            .map_or_default(|error| error.to_string());
        assert!(error.contains(named), "{key}={value}: {error}");
    }
}

#[test]
fn a_malformed_setting_stops_the_build() {
    for (key, value) in [
        ("LIKES_REACTIONS", "like,,love"),
        ("LIKES_WEIGHTS", "like:heavy"),
        ("LIKES_WEIGHTS", "like"),
        ("LIKES_TRENDING_WINDOW", "soon"),
        ("LIKES_TRENDING_WINDOW", "7 fortnights"),
        ("LIKES_TRENDING_DRIVER_EXPRESSIONS", "[1]"),
        ("LIKES_TRENDING_DRIVER_EXPRESSIONS", r#"{"sqlite": 1}"#),
        ("LIKES_BROADCAST_CHANNEL_TYPE", "pubilc"),
        ("LIKES_BROADCAST_CHANNEL_TYPE", "Private"),
        ("LIKES_BROADCAST", "yes please"),
    ] {
        let built = std::panic::catch_unwind(|| common::configure_with(&[(key, value)]).create());
        assert!(built.is_err(), "{key}={value} built");
    }
}

#[test]
fn the_setting_types_parse_and_print() {
    let parse = |text: &str| text.parse::<Reactions>().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(parse("like, love,like").0, ["like", "love"]);
    assert_eq!(parse("like,love").to_string(), "like,love");
    assert!(parse("like").contains("like"));

    let weights: Weights = "like:1, love:4.5,like:2"
        .parse()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(weights.0, [("like".to_owned(), 2.0), ("love".to_owned(), 4.5)]);
    assert_eq!(weights.to_string(), "like:2,love:4.5");
    assert!(":1".parse::<Weights>().is_err());

    let expressions: DriverExpressions = r#"{"pgsql": "COUNT(*)", "mysql": null, "sqlite": " "}"#
        .parse()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(expressions.0.len(), 1);
    assert_eq!(expressions.to_string(), r#"{"pgsql":"COUNT(*)"}"#);
    assert_eq!(DriverExpressions::default().to_string(), "");

    for (text, kind) in [
        ("private", ChannelType::Private),
        ("public", ChannelType::Public),
        ("presence", ChannelType::Presence),
    ] {
        assert_eq!(text.parse::<ChannelType>(), Ok(kind));
        assert_eq!(kind.to_string(), text);
    }

    let window: Window = "1 week 12 hours 30 minutes 15 seconds"
        .parse()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(window.to_string(), "1 weeks 12 hours 30 minutes 15 seconds");
    let calendar: Window = "1 year 2 months 3 days"
        .parse()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(calendar.to_string(), "1 years 2 months 3 days");
    assert_eq!(
        "0 days".parse::<Window>().map(|window| window.to_string()),
        Ok("0 seconds".to_owned())
    );
    assert!("-1 days".parse::<Window>().is_err());
    assert!("7".parse::<Window>().is_err());
    assert!("x days".parse::<Window>().is_err());
    let now: laravel::time::Timestamp = "2026-03-31T12:00:00Z".parse().unwrap_or_else(|error| panic!("{error}"));
    let month: Window = "1 month".parse().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(month.since(now).to_string(), "2026-02-28T12:00:00Z");
    assert_eq!(Window::from("2 days").to_string(), "2 days");
}

#[test]
#[should_panic(expected = "the default `soon` is invalid")]
fn an_invalid_code_default_panics() {
    let _ = Window::from("soon");
}

#[test]
#[should_panic(expected = "the default `,` is invalid")]
fn an_invalid_reactions_default_panics() {
    let _ = Reactions::from(",");
}
