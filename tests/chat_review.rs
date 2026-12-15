//! The claude.ai chat review findings (2026-12-15), pinned. The string-key builds pin #1 in
//! `string_keys.rs`.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use common::{Actor, Post};
use laravel::broadcast;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use likes_for_rust_laravel::{
    GivesLikes, HasLikes, LikeRequest, Liked, LikesApi, LikesFake, ModelRef, RefKey, like_counts, liked_states, likes,
};
use serde_json::json;

/// The spelling a caller may use for `id` that parses to the same stored key.
fn other_spelling(id: &RefKey) -> RefKey {
    RefKey::String(id.to_string())
}

#[laravel::test(app = common::create_broadcasting)]
async fn f1_a_key_written_another_way_is_stored_and_read_canonically(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let broadcasts = broadcast::fake();
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    let canonical = ModelRef::of(&post);
    let spelled = ModelRef::new(canonical.kind.clone(), other_spelling(&canonical.id));

    likes()
        .await?
        .like(LikeRequest::new(spelled.clone()).actor(ModelRef::of(&ada)))
        .await?;
    broadcasts.assert_broadcasted_where::<Liked>(|sent| sent.payload["likeable_id"] == json!(post.id));

    let counts = like_counts(std::slice::from_ref(&spelled), None).await?;
    assert_eq!(counts.len(), 1);
    assert_eq!(counts.get(&spelled), Some(&1));
    let states = liked_states(std::slice::from_ref(&spelled), Some(ModelRef::of(&ada)), None).await?;
    assert_eq!(states.len(), 1);
    assert!(states.get(&spelled).is_some_and(|state| state.is_liked));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn f1_the_fake_records_the_stored_spelling(app: Application) -> laravel::Result<()> {
    let fake = std::sync::Arc::new(LikesFake::new());
    app.swap_as(fake.clone() as std::sync::Arc<dyn LikesApi>);
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    let spelled = ModelRef::new("PostTestModel", post.id.to_string());
    likes()
        .await?
        .like(LikeRequest::new(spelled.clone()).actor(ModelRef::new("ActorTestModel", ada.id.to_string())))
        .await?;
    fake.assert_liked_by(&ModelRef::of(&ada), &ModelRef::of(&post), None);
    assert_eq!(fake.recorded()[0].likeable.id, RefKey::Int(post.id));
    assert!(matches!(fake.recorded()[0].likeable.id, RefKey::Int(_)));
    Ok(())
}

#[model(table = "posts", morph = "App\\Models\\Post")]
struct PhpPost {
    id: i64,
    #[default]
    title: String,
    created_at: Option<Timestamp>,
    updated_at: Option<Timestamp>,
}

impl HasLikes for PhpPost {}

#[laravel::test(app = common::create_broadcasting)]
async fn f2_a_php_class_morph_broadcasts_on_a_dotted_channel_with_a_basename(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let broadcasts = broadcast::fake();
    let ada = create!(Actor {}).await?;
    let post = create!(PhpPost {}).await?;
    ada.like(&post, None).await?;
    let channel = format!("private-likes.App.Models.Post.{}", post.id);
    broadcasts.assert_broadcasted_where::<Liked>(|sent| {
        sent.channels == [channel.clone()] && sent.payload["likeable_type"] == json!("Post")
    });
    Ok(())
}

#[laravel::test]
async fn f3_a_channel_prefix_a_channel_cant_carry_fails_the_boot() {
    for prefix in ["my likes", "likes/x", &"x".repeat(180)] {
        let booted = common::configure_with(&[("LIKES_BROADCAST_CHANNEL_PREFIX", prefix)])
            .create()
            .boot()
            .await;
        assert!(booted.is_err(), "{prefix:?} booted");
    }
    common::configure_with(&[("LIKES_BROADCAST_CHANNEL_PREFIX", "app_likes-v2")])
        .create()
        .boot()
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

#[laravel::test]
async fn f5_values_the_database_cant_store_fail_the_boot() {
    let long = "r".repeat(65);
    for envs in [
        vec![("LIKES_REACTIONS", format!("like,{long}"))],
        vec![("LIKES_WEIGHTS", "like:10000000000".to_owned())],
        vec![("LIKES_DEFAULT_WEIGHT", "-10000000000".to_owned())],
        vec![("LIKES_TRENDING_RECENT_MULTIPLIER", "1e10".to_owned())],
    ] {
        let envs: Vec<(&str, &str)> = envs.iter().map(|(key, value)| (*key, value.as_str())).collect();
        let booted = common::configure_with(&envs).create().boot().await;
        assert!(booted.is_err(), "{envs:?} booted");
    }
}
