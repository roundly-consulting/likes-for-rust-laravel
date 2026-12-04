//! Fixes from the wave 2b dual review: extreme trending windows, unchecked `LikeData`, string
//! keys on the trait reads, and the actor never following a request into its jobs.

#![allow(missing_docs)]

mod common;

use std::sync::{Mutex, PoisonError};

use common::{Actor, Post};
use laravel::model::{create, model};
use laravel::queue::{Queueable, job};
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use likes_for_rust_laravel::actions::AddLike;
use likes_for_rust_laravel::{GivesLikes, HasLikes, Like, LikeData, LikeRequest, LikesError, Window, likes, set_actor};
use package_toolkit_for_rust_laravel::reference::ModelRef;

#[test]
fn a_window_past_what_jiff_holds_counts_everything_as_recent() {
    let now: Timestamp = "2026-03-31T12:00:00Z".parse().unwrap_or_else(|error| panic!("{error}"));
    let floor: Timestamp = "1000-01-01T00:00:00Z".parse().unwrap_or_else(|error| panic!("{error}"));
    for text in [
        "20000 years",
        "15000 years",
        "100000 months 100000 months 100000 months",
        "100000 years 100000 years",
    ] {
        let window: Window = text.parse().unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(window.since(now), floor, "{text}");
    }
    let week: Window = "1 week".parse().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(week.since(now).to_string(), "2026-03-24T12:00:00Z");
}

fn create_with_long_window() -> Application {
    common::configure_with(&[("LIKES_TRENDING_WINDOW", "20000 years")]).create()
}

#[laravel::test(app = create_with_long_window)]
async fn a_long_trending_window_builds_its_query(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.likes_as_self(None).like(&post).await?;
    // The cut-off itself is pinned by the `Window::since` test above; this one runs the query.
    let ranked = Post::query()
        .order_by(likes_for_rust_laravel::scopes::trending_score::<Post>(None)?.desc())
        .get()
        .await?;
    assert_eq!(ranked.len(), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_unchecked_like_data_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = create!(Post {}).await?;
    let data = LikeData::new(ModelRef::new("ActorTestModel", 1), ModelRef::of(&post), None)?;
    assert_eq!(data.reaction(), "like");
    assert_eq!(data.actor(), &ModelRef::new("ActorTestModel", 1));
    assert!(matches!(
        LikeData::new(ModelRef::new("user", "abc"), ModelRef::of(&post), None),
        Err(LikesError::UnsupportedKey(_))
    ));
    assert!(AddLike::new().execute(&data).await?);
    assert_eq!(Like::query().count().await?, 1);
    Ok(())
}

#[model(table = "badges", morph = "badge")]
pub struct Badge {
    pub id: Uuid,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl GivesLikes for Badge {}
impl HasLikes for Badge {}

#[laravel::test(app = common::create)]
async fn string_keyed_models_fail_the_trait_reads(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let badge = create!(Badge {}).await?;
    assert!(matches!(badge.likes_given(), Err(LikesError::UnsupportedKey(_))));
    assert!(matches!(badge.likes_received(), Err(LikesError::UnsupportedKey(_))));
    let post = create!(Post {}).await?;
    assert_eq!(post.likes_received()?.count().await?, 0);
    Ok(())
}

static OUTCOME: Mutex<Option<String>> = Mutex::new(None);

#[derive(Queueable)]
pub struct LikeWithoutActor {
    pub post_id: i64,
}

#[job]
impl LikeWithoutActor {
    async fn handle(self) -> laravel::Result<()> {
        let outcome = likes()
            .await?
            .like(LikeRequest::new(ModelRef::new("PostTestModel", self.post_id)))
            .await;
        *OUTCOME.lock().unwrap_or_else(PoisonError::into_inner) = Some(match outcome {
            Ok(liked) => format!("liked: {liked}"),
            Err(error) => format!("{error:?}"),
        });
        Ok(())
    }
}

#[laravel::test(app = common::create)]
async fn the_requests_actor_never_follows_it_into_a_job(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    set_actor(ModelRef::of(&ada)).await;
    assert!(likes().await?.has(LikeRequest::new(ModelRef::of(&post))).await.is_ok());
    LikeWithoutActor { post_id: post.id }.dispatch().await?;
    let outcome = OUTCOME.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(outcome.as_deref(), Some("NoAuthenticatedActor"));
    assert!(!post.is_liked_by(&ada, None).await?);
    Ok(())
}
