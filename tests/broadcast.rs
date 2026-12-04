//! Opt-in broadcasts: names, channels and the id-only payloads.

mod common;

use common::{Actor, Comment, Post};
use laravel::broadcast;
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{GivesLikes, Liked, ReactionChanged, Unliked};
use serde_json::json;

#[laravel::test(app = common::create)]
async fn nothing_broadcasts_by_default(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let broadcasts = broadcast::fake();
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, None).await?;
    ada.unlike(&post, None).await?;
    broadcasts.assert_nothing_broadcasted();
    Ok(())
}

#[laravel::test(app = common::create_broadcasting)]
async fn each_change_broadcasts_on_the_likeables_private_channel(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let broadcasts = broadcast::fake();
    let ada = create!(Actor {}).await?;
    let comment = create!(Comment {}).await?;

    ada.react(&comment, None).await?;
    ada.react(&comment, Some("love")).await?;
    ada.unlike(&comment, Some("love")).await?;

    let channel = format!("private-likes.comment.{}", comment.id);
    broadcasts
        .assert_broadcasted_times::<Liked>(1)
        .assert_broadcasted_times::<ReactionChanged>(1)
        .assert_broadcasted_times::<Unliked>(1)
        .assert_broadcasted_where::<ReactionChanged>(|sent| {
            sent.name == "reaction.changed"
                && sent.channels == [channel.clone()]
                && sent.payload["from"] == json!("like")
                && sent.payload["to"] == json!("love")
                && sent.payload.get("type").is_none()
        })
        .assert_broadcasted_where::<Unliked>(|sent| {
            sent.name == "like.removed"
                && sent.payload["type"] == json!("love")
                && sent.payload["actor_type"] == json!("ActorTestModel")
                && sent.payload["likeable_type"] == json!("comment")
                && sent.payload.as_object().map(serde_json::Map::len) == Some(6)
        });
    Ok(())
}

fn create_public() -> Application {
    common::configure_with(&[
        ("LIKES_BROADCAST", "true"),
        ("LIKES_BROADCAST_CHANNEL_TYPE", "public"),
        ("LIKES_BROADCAST_CHANNEL_PREFIX", "feed"),
    ])
    .create()
}

#[laravel::test(app = create_public)]
async fn the_prefix_and_a_public_channel_are_configurable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let broadcasts = broadcast::fake();
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, None).await?;
    let channel = format!("feed.PostTestModel.{}", post.id);
    broadcasts
        .assert_broadcasted_where::<Liked>(|sent| sent.name == "like.created" && sent.channels == [channel.clone()]);
    Ok(())
}

fn create_presence() -> Application {
    common::configure_with(&[
        ("LIKES_BROADCAST", "true"),
        ("LIKES_BROADCAST_CHANNEL_TYPE", "presence"),
    ])
    .create()
}

#[laravel::test(app = create_presence)]
async fn a_presence_channel_is_configurable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let broadcasts = broadcast::fake();
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, None).await?;
    let channel = format!("presence-likes.PostTestModel.{}", post.id);
    broadcasts.assert_broadcasted_where::<Liked>(|sent| sent.channels == [channel.clone()]);
    Ok(())
}
