//! Actors and likeables keyed by UUID or ULID (`LIKES_KEY_TYPE=uuid|ulid`), built with the
//! `uuid-keys` / `ulid-keys` feature: `cargo test --features sqlite,uuid-keys --test string_keys`.

#![cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]

mod common;

use laravel::testing::prelude::*;
use likes_for_rust_laravel::{
    Like, LikeRequest, LikesError, LikesFake, ModelRef, RefKey, key_type, like_counts, liked_states, likes,
};

fn keyed() -> Application {
    common::configure_with(&[("LIKES_KEY_TYPE", key_type())]).create()
}

fn key(n: u8) -> String {
    if key_type() == "uuid" {
        format!("0193b6a2-6f1e-7c3a-9d2b-4c5e6f7081{n:02}")
    } else {
        format!("01HZY3M5Q8V2N4K6R9T0W1X2{n:02}")
    }
}

fn reference(kind: &str, n: u8) -> ModelRef {
    ModelRef::new(kind, RefKey::String(key(n)))
}

#[laravel::test(app = keyed)]
async fn string_keyed_actors_like_string_keyed_records(_app: Application) -> laravel::Result<()> {
    let ada = reference("user", 1);
    let post = reference("post", 2);
    let other = reference("post", 3);
    assert!(
        likes()
            .await?
            .like(LikeRequest::new(post.clone()).actor(ada.clone()))
            .await?
    );
    assert!(
        likes()
            .await?
            .has(LikeRequest::new(post.clone()).actor(ada.clone()))
            .await?
    );
    assert_eq!(likes().await?.count(&post, None).await?, 1);

    let counts = like_counts(&[post.clone(), other.clone()], None).await?;
    assert_eq!(counts.get(&post), Some(&1));
    assert_eq!(counts.get(&other), Some(&0));

    let row = Like::query().first().await?.expect("the like row");
    assert_eq!(row.actor().id.to_string().to_uppercase(), key(1).to_uppercase());
    assert_eq!(row.likeable().kind, "post");

    let integer = ModelRef::new("post", 5_i64);
    let error = likes().await?.like(LikeRequest::new(integer).actor(ada)).await.err();
    assert!(matches!(error, Some(LikesError::UnsupportedKey(_))));
    Ok(())
}

#[laravel::test(app = keyed)]
async fn the_factory_writes_string_keys(_app: Application) -> laravel::Result<()> {
    let like = Like::factory().for_actor(&reference("user", 4)).create().await?;
    assert_eq!(like.actor().kind, "user");
    Ok(())
}

#[laravel::test]
async fn the_boot_refuses_a_key_type_this_build_does_not_store() {
    let booted = common::configure_with(&[("LIKES_KEY_TYPE", "bigint")])
        .create()
        .boot()
        .await;
    assert!(booted.is_err());
    keyed().boot().await.unwrap_or_else(|error| panic!("{error}"));
}

/// The same key in the other letter case (a parser accepts both; the column holds one).
fn respelled(reference: &ModelRef) -> ModelRef {
    let id = reference.id.to_string();
    let other = if id.chars().any(|c| c.is_ascii_uppercase()) {
        id.to_lowercase()
    } else {
        id.to_uppercase()
    };
    ModelRef::new(reference.kind.clone(), RefKey::String(other))
}

#[laravel::test(app = keyed)]
async fn chat_review_f1_a_key_in_the_other_case_reads_back_under_the_callers_spelling(
    _app: Application,
) -> laravel::Result<()> {
    let ada = reference("user", 7);
    let post = reference("post", 8);
    let spelled = respelled(&post);
    likes()
        .await?
        .like(LikeRequest::new(spelled.clone()).actor(respelled(&ada)))
        .await?;

    let counts = like_counts(std::slice::from_ref(&spelled), None).await?;
    assert_eq!(counts.get(&spelled), Some(&1));
    let states = liked_states(std::slice::from_ref(&spelled), Some(ada.clone()), None).await?;
    assert!(states.get(&spelled).is_some_and(|state| state.is_liked));

    Ok(())
}

#[laravel::test(app = keyed)]
async fn chat_review_f1_the_fake_records_the_stored_spelling(app: Application) -> laravel::Result<()> {
    let fake = std::sync::Arc::new(LikesFake::new());
    app.swap_as(fake.clone() as std::sync::Arc<dyn likes_for_rust_laravel::LikesApi>);
    let ada = reference("user", 9);
    let post = reference("post", 10);
    likes()
        .await?
        .like(LikeRequest::new(respelled(&post)).actor(respelled(&ada)))
        .await?;
    let row = Like::query().first().await?.expect("the like row");
    fake.assert_liked_by(&row.actor(), &row.likeable(), None);
    fake.assert_liked(&respelled(&post), None);
    Ok(())
}

/// Q28: ULID actor and likeable keys are stored lower case, as PHP's `HasUlids` writes them, so rows
/// PHP wrote are found however the caller spells the key.
#[cfg(feature = "ulid-keys")]
#[laravel::test(app = keyed)]
async fn ulid_host_keys_are_stored_and_matched_lower_case(_app: Application) -> laravel::Result<()> {
    let ada = reference("user", 11);
    let post = reference("post", 12);
    likes()
        .await?
        .like(LikeRequest::new(post.clone()).actor(ada.clone()))
        .await?;
    let actors: Vec<String> = laravel::db::table("likes")
        .select(["actor_id"])
        .pluck("actor_id")
        .await?;
    let likeables: Vec<String> = laravel::db::table("likes")
        .select(["likeable_id"])
        .pluck("likeable_id")
        .await?;
    assert_eq!(actors, vec![key(11).to_lowercase()]);
    assert_eq!(likeables, vec![key(12).to_lowercase()]);
    assert_eq!(likes().await?.count(&respelled(&post), None).await?, 1);
    Ok(())
}

/// A ULID key is read in one case, upper or lower, never mixed: one row answers to two spellings
/// at most (Laravel Rust 0.4's parser alone would take `01Hzy…`).
#[cfg(feature = "ulid-keys")]
#[laravel::test(app = keyed)]
async fn a_mixed_case_ulid_key_is_refused(_app: Application) -> laravel::Result<()> {
    let mixed = ModelRef::new("post", RefKey::String("01Hzy3M5Q8V2N4K6R9T0W1X213".to_owned()));
    let error = likes()
        .await?
        .like(LikeRequest::new(mixed).actor(reference("user", 14)))
        .await
        .err();
    assert!(matches!(error, Some(LikesError::UnsupportedKey(_))), "{error:?}");
    Ok(())
}
