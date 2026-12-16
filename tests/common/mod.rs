//! Host fixtures: actors, posts and comments, with the morph names the PHP contract scenario
//! maps (`ActorTestModel`, `PostTestModel`), and the test application.

#![allow(dead_code)]

use laravel::foundation::ApplicationBuilder;
use laravel::model::model;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use likes_for_rust_laravel::{GivesLikes, HasLikes, LikesServiceProvider};
use package_toolkit_for_rust_laravel::database::SoftDeletable;

laravel::db::migrations!(fn fixture_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

#[model(table = "actors", morph = "ActorTestModel")]
pub struct Actor {
    pub id: i64,
    #[default]
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl GivesLikes for Actor {}

impl SoftDeletable for Actor {}

#[model(table = "posts", morph = "PostTestModel")]
pub struct Post {
    pub id: i64,
    #[default]
    pub title: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl HasLikes for Post {}

/// Soft-deleted, as a PHP model with `SoftDeletes`; the model doesn't map the column.
impl SoftDeletable for Post {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

#[model(table = "comments", morph = "comment")]
pub struct Comment {
    pub id: i64,
    #[default]
    pub body: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl HasLikes for Comment {}

impl SoftDeletable for Comment {}

/// The `likes.id` type this build stores (the `ulid-ids` / `uuid-ids` CI legs).
pub fn primary_key_type() -> &'static str {
    if cfg!(feature = "ulid-ids") {
        "ulid"
    } else if cfg!(feature = "uuid-ids") {
        "uuid"
    } else {
        "bigint"
    }
}

/// The test application with extra environment.
pub fn configure_with(envs: &[(&str, &str)]) -> ApplicationBuilder {
    let mut all = vec![
        (
            "DB_CONNECTION".to_owned(),
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL".to_owned(),
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
        ("LIKES_PRIMARY_KEY_TYPE".to_owned(), primary_key_type().to_owned()),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    testing_for_rust_laravel::app::configure(DIR, LikesServiceProvider)
        .with_envs(all)
        .with_migrations(fixture_migrations())
        .refresh_database()
}

pub fn configure() -> ApplicationBuilder {
    configure_with(&[])
}

pub fn create() -> Application {
    configure().create()
}

/// `like`, `love`, `wow`, weighted `like:1,love:4` (the PHP contract scenario).
pub fn create_reactions() -> Application {
    configure_with(&[("LIKES_REACTIONS", "like,love,wow"), ("LIKES_WEIGHTS", "like:1,love:4")]).create()
}

/// With broadcasting on.
pub fn create_broadcasting() -> Application {
    configure_with(&[
        ("LIKES_REACTIONS", "like,love,wow"),
        ("LIKES_WEIGHTS", "like:1,love:4"),
        ("LIKES_BROADCAST", "true"),
    ])
    .create()
}
