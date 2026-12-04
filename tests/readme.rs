//! The README's usage example, run as written.

mod common;

use common::{Actor, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{GivesLikes, HasLikes, likes_as, likes_for, scopes};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::json;

fn create() -> Application {
    common::configure_with(&[("LIKES_REACTIONS", "like,love,wow")]).create()
}

#[laravel::test(app = create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let bob = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    let quiet = create!(Post {}).await?;

    assert!(ada.like(&post, None).await?);
    assert!(ada.like(&post, None).await?);
    assert!(ada.react(&post, Some("love")).await?);
    assert!(likes_as(&bob).reaction("wow").toggle(&post).await?);

    assert_eq!(likes_for(&post).count(None).await?, 2);
    assert!(post.is_liked_by(&ada, Some("love")).await?);
    assert_eq!(
        post.reaction_summary(Some(ModelRef::of(&ada))).await?.to_array(),
        json!({"total": 2, "counts": {"love": 1, "wow": 1}, "top": "love", "viewer": "love"})
    );

    let trending = Post::query()
        .order_by(scopes::trending_score::<Post>(None)?.desc())
        .get()
        .await?;
    let ids: Vec<i64> = trending.iter().map(|post| post.id).collect();
    assert_eq!(ids, vec![post.id, quiet.id]);
    Ok(())
}
