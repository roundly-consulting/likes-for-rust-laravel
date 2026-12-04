//! `react`: exactly one active reaction per actor + likeable, one event per real change.

mod common;

use common::{Actor, Post};
use laravel::event::{self, EventFake};
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{
    GivesLikes, HasLikes, Like, LikeRequest, Liked, LikesError, ReactionChanged, Unliked, likes, likes_as, set_actor,
};
use package_toolkit_for_rust_laravel::reference::ModelRef;

async fn active_types() -> laravel::Result<Vec<String>> {
    Ok(Like::query()
        .filter(Like::active())
        .order_by(Like::reaction.asc())
        .get()
        .await?
        .into_iter()
        .map(|like| like.reaction)
        .collect())
}

async fn all_rows() -> laravel::Result<u64> {
    Like::query().count().await
}

/// `liked:x`, `unliked:x` and `changed:x>y`, grouped by kind (the fake keeps order per type).
fn recorded(events: &EventFake) -> Vec<String> {
    let mut recorded: Vec<String> = Vec::new();
    recorded.extend(
        events
            .dispatched::<Liked>()
            .iter()
            .map(|event| format!("liked:{}", event.reaction)),
    );
    recorded.extend(
        events
            .dispatched::<ReactionChanged>()
            .iter()
            .map(|event| format!("changed:{}>{}", event.from, event.to)),
    );
    recorded.extend(
        events
            .dispatched::<Unliked>()
            .iter()
            .map(|event| format!("unliked:{}", event.reaction)),
    );
    recorded
}

fn fake() -> EventFake {
    event::fake()
        .only::<Liked>()
        .only::<Unliked>()
        .only::<ReactionChanged>()
}

async fn setup() -> laravel::Result<(Actor, Post)> {
    Ok((create!(Actor {}).await?, create!(Post {}).await?))
}

#[laravel::test(app = common::create_reactions)]
async fn a_first_reaction_is_a_like(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    let events = fake();

    assert!(ada.react(&post, Some("love")).await?);

    assert_eq!(active_types().await?, ["love"]);
    assert_eq!(recorded(&events), ["liked:love"]);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn the_same_reaction_again_changes_nothing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    ada.react(&post, Some("love")).await?;
    let events = fake();

    assert!(ada.react(&post, Some("love")).await?);

    assert_eq!(active_types().await?, ["love"]);
    assert_eq!(recorded(&events).len(), 0);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn another_reaction_switches_the_row_in_place(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    ada.react(&post, None).await?;
    let id = ada.likes_given()?.first().await?.map(|like| like.id);
    let events = fake();

    ada.switch_reaction(&post, Some("love")).await?;

    assert_eq!(active_types().await?, ["love"]);
    assert_eq!(all_rows().await?, 1);
    assert_eq!(ada.likes_given()?.first().await?.map(|like| like.id), id);
    assert_eq!(recorded(&events), ["changed:like>love"]);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn an_unknown_reaction_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    assert!(matches!(
        ada.react(&post, Some("nope")).await,
        Err(LikesError::InvalidReactionType { .. })
    ));
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn a_removed_reaction_is_reused_and_retyped(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    ada.react(&post, Some("like")).await?;
    ada.unlike(&post, Some("like")).await?;
    let events = fake();

    ada.react(&post, Some("love")).await?;

    assert_eq!(active_types().await?, ["love"]);
    assert_eq!(all_rows().await?, 1);
    assert_eq!(recorded(&events), ["liked:love"]);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn several_active_reactions_collapse_onto_the_active_target(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    ada.like(&post, Some("love")).await?;
    ada.like(&post, Some("wow")).await?;
    let events = fake();

    assert!(ada.react(&post, Some("love")).await?);

    assert_eq!(active_types().await?, ["love"]);
    assert_eq!(post.reaction_summary(None).await?.count_for("love"), 1);
    assert_eq!(recorded(&events), ["unliked:wow"]);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn the_newest_active_reaction_switches_and_the_rest_go(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    ada.like(&post, Some("love")).await?;
    ada.like(&post, Some("wow")).await?;
    let events = fake();

    ada.react(&post, Some("like")).await?;

    assert_eq!(active_types().await?, ["like"]);
    assert_eq!(all_rows().await?, 2);
    assert_eq!(recorded(&events), ["changed:wow>like", "unliked:love"]);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn the_target_types_removed_row_is_restored_instead_of_colliding(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    ada.like(&post, Some("like")).await?;
    ada.unlike(&post, Some("like")).await?;
    ada.like(&post, Some("love")).await?;
    let events = fake();

    ada.react(&post, Some("like")).await?;

    assert_eq!(active_types().await?, ["like"]);
    assert_eq!(all_rows().await?, 2);
    assert_eq!(recorded(&events), ["changed:love>like"]);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn the_target_row_is_reused_when_only_removed_reactions_remain(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;
    ada.like(&post, Some("love")).await?;
    ada.like(&post, Some("wow")).await?;
    ada.unlike(&post, Some("love")).await?;
    ada.unlike(&post, Some("wow")).await?;
    let events = fake();

    ada.react(&post, Some("love")).await?;

    assert_eq!(active_types().await?, ["love"]);
    assert_eq!(all_rows().await?, 2);
    assert_eq!(recorded(&events), ["liked:love"]);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn the_builder_and_the_resolved_actor_react_too(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, post) = setup().await?;

    likes_as(&ada).reaction("like").react(&post).await?;
    likes_as(&ada).reaction("love").react(&post).await?;
    assert_eq!(active_types().await?, ["love"]);

    set_actor(ModelRef::of(&ada)).await;
    likes()
        .await?
        .react(LikeRequest::new(ModelRef::of(&post)).reaction("wow"))
        .await?;
    assert_eq!(active_types().await?, ["wow"]);
    Ok(())
}
