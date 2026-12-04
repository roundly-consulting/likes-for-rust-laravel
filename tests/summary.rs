//! The reaction summary and the API resource.

mod common;

use common::{Actor, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{GivesLikes, HasLikes, Like, LikeResource, ReactionSummary, likes_for};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::json;

#[laravel::test(app = common::create_reactions)]
async fn the_summary_counts_per_type_and_names_the_top_one(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let bob = create!(Actor {}).await?;
    let cyd = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, Some("love")).await?;
    bob.like(&post, Some("wow")).await?;
    cyd.like(&post, Some("wow")).await?;
    cyd.like(&post, Some("like")).await?;
    cyd.unlike(&post, Some("like")).await?;

    let summary = post.reaction_summary(Some(ModelRef::of(&bob))).await?;
    assert_eq!(summary.total, 3);
    assert_eq!(summary.count_for("wow"), 2);
    assert_eq!(summary.count_for("like"), 0);
    assert!(summary.has("love"));
    assert!(!summary.has("like"));
    assert_eq!(summary.top.as_deref(), Some("wow"));
    assert_eq!(summary.viewer_reaction.as_deref(), Some("wow"));
    assert_eq!(serde_json::to_value(&summary)?, summary.to_array());
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn a_tie_goes_to_the_first_configured_type(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let bob = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, Some("wow")).await?;
    bob.like(&post, Some("love")).await?;
    assert_eq!(likes_for(&post).summary(None).await?.top.as_deref(), Some("love"));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn unconfigured_types_fall_back_by_count_then_alphabetically(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = create!(Post {}).await?;
    let on = ModelRef::of(&post);
    for (actor, reaction) in [(1_i64, "haha"), (2, "wow"), (3, "wow")] {
        Like::factory()
            .for_actor(&ModelRef::new("ActorTestModel", actor))
            .for_likeable(&on)
            .of_type(reaction)
            .create()
            .await?;
    }
    assert_eq!(post.reaction_summary(None).await?.top.as_deref(), Some("wow"));

    let tied = create!(Post {}).await?;
    let on = ModelRef::of(&tied);
    for (actor, reaction) in [(1_i64, "wow"), (2, "haha")] {
        Like::factory()
            .for_actor(&ModelRef::new("ActorTestModel", actor))
            .for_likeable(&on)
            .of_type(reaction)
            .create()
            .await?;
    }
    assert_eq!(tied.reaction_summary(None).await?.top.as_deref(), Some("haha"));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_empty_summary_has_no_top_and_empty_arrays(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = create!(Post {}).await?;
    let summary = post.reaction_summary(None).await?;
    assert_eq!(summary, ReactionSummary::default());
    assert_eq!(
        summary.to_array(),
        json!({"total": 0, "counts": [], "top": null, "viewer": null})
    );
    let resource = post.to_like_array(None).await?;
    assert_eq!(resource, LikeResource::default());
    assert_eq!(
        serde_json::to_value(&resource)?,
        json!({"count": 0, "viewer_state": {"liked": false, "reaction": null}, "breakdown": []})
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_resource_carries_the_viewers_state(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, None).await?;
    let resource = likes_for(&post).resource(Some(ModelRef::of(&ada))).await?;
    let json = resource.to_json();
    assert_eq!(
        json,
        json!({"count": 1, "viewer_state": {"liked": true, "reaction": "like"}, "breakdown": {"like": 1}})
    );
    testing_for_rust_laravel::json::assert_no_class_names(&json);
    Ok(())
}
