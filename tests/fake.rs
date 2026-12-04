//! The fake: it still performs every write and records it for the `assert_*` helpers.

mod common;

use std::sync::Arc;

use common::{Actor, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{
    BulkLikeRequest, GivesLikes, HasLikes, LikeRequest, LikesApi, LikesFake, Operation, likes, likes_as, likes_for,
};
use package_toolkit_for_rust_laravel::reference::ModelRef;

type Check = (&'static str, Box<dyn Fn()>);

fn swap(app: &Application) -> Arc<LikesFake> {
    let fake = Arc::new(LikesFake::new());
    app.swap_as(fake.clone() as Arc<dyn LikesApi>);
    fake
}

#[laravel::test(app = common::create_reactions)]
async fn the_fake_records_and_still_performs_writes(app: Application) -> laravel::Result<()> {
    let fake = swap(&app);
    let ada = create!(Actor {}).await?;
    let bob = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    let other = create!(Post {}).await?;
    let (ada_ref, bob_ref, post_ref, other_ref) = (
        ModelRef::of(&ada),
        ModelRef::of(&bob),
        ModelRef::of(&post),
        ModelRef::of(&other),
    );

    fake.assert_nothing_liked();
    fake.assert_nothing_unliked();
    fake.assert_nothing_reacted();
    fake.assert_not_liked(&post_ref);

    ada.like(&post, None).await?;
    likes_as(&bob).reaction("love").like(&post).await?;
    assert_eq!(post.likes_count(None).await?, 2);
    fake.assert_liked(&post_ref, None);
    fake.assert_liked(&post_ref, Some("love"));
    fake.assert_liked_by(&ada_ref, &post_ref, None);
    fake.assert_liked_by(&bob_ref, &post_ref, Some("love"));
    fake.assert_liked_count(2);
    fake.assert_liked_times(&post_ref, 2);
    fake.assert_not_liked(&other_ref);

    bob.unlike(&post, Some("love")).await?;
    fake.assert_unliked(&post_ref, Some("love"), Some(&bob_ref));
    fake.assert_unliked(&post_ref, None, None);

    ada.react(&post, Some("wow")).await?;
    fake.assert_reacted(&post_ref, Some("wow"), Some(&ada_ref));
    assert!(post.is_liked_by(&ada, Some("wow")).await?);

    // A toggle records what it did.
    ada.toggle_like(&other, None).await?;
    ada.toggle_like(&other, None).await?;
    fake.assert_liked_times(&other_ref, 1);
    fake.assert_unliked(&other_ref, None, Some(&ada_ref));

    // Bulk writes record one entry per likeable.
    let api = likes().await?;
    api.like_many(BulkLikeRequest::new([post_ref.clone(), other_ref.clone()]).actor(bob_ref.clone()))
        .await?;
    api.unlike_many(BulkLikeRequest::new([other_ref.clone()]).actor(bob_ref.clone()))
        .await?;
    fake.assert_liked_by(&bob_ref, &other_ref, None);
    fake.assert_unliked(&other_ref, None, Some(&bob_ref));

    // Reads pass through.
    assert!(
        api.has(LikeRequest::new(post_ref.clone()).actor(bob_ref.clone()))
            .await?
    );
    assert_eq!(api.count(&post_ref, None).await?, 2);
    assert!(api.liked_by(&post_ref, &ada_ref, Some("wow")).await?);
    assert_eq!(likes_for(&post).summary(Some(ada_ref.clone())).await?.total, 2);
    assert_eq!(api.counts(std::slice::from_ref(&post_ref), None).await?[&post_ref], 2);
    assert!(
        api.liked_states(std::slice::from_ref(&post_ref), Some(ada_ref), None)
            .await?[&post_ref]
            .is_liked
    );

    let operations: Vec<Operation> = fake.recorded().iter().map(|record| record.operation).collect();
    assert_eq!(
        operations
            .iter()
            .filter(|operation| **operation == Operation::React)
            .count(),
        1
    );
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn a_refused_write_is_not_recorded(app: Application) -> laravel::Result<()> {
    let fake = swap(&app);
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;

    assert!(ada.like(&post, Some("angry")).await.is_err());
    assert!(
        likes()
            .await?
            .react(LikeRequest::new(ModelRef::of(&post)))
            .await
            .is_err()
    );
    assert!(
        likes()
            .await?
            .like_many(BulkLikeRequest::new([ModelRef::of(&post)]))
            .await
            .is_err()
    );
    fake.assert_nothing_liked();
    fake.assert_nothing_reacted();
    assert_eq!(fake.recorded().len(), 0);
    Ok(())
}

#[test]
#[should_panic(expected = "Expected a like to be recorded for the model, but none was.")]
fn assert_liked_fails_without_a_like() {
    LikesFake::new().assert_liked(&ModelRef::new("post", 1_i64), None);
}

#[test]
#[should_panic(expected = "Expected the actor to have liked the model")]
fn assert_liked_by_fails_without_a_like() {
    LikesFake::new().assert_liked_by(&ModelRef::new("user", 1_i64), &ModelRef::new("post", 1_i64), None);
}

#[test]
#[should_panic(expected = "Expected [1] likes to be recorded.")]
fn assert_liked_count_fails_on_another_count() {
    LikesFake::new().assert_liked_count(1);
}

#[test]
#[should_panic(expected = "Expected the model to be liked [2] times.")]
fn assert_liked_times_fails_on_another_count() {
    LikesFake::new().assert_liked_times(&ModelRef::new("post", 1_i64), 2);
}

#[test]
#[should_panic(expected = "Expected an unlike to be recorded for the model, but none was.")]
fn assert_unliked_fails_without_an_unlike() {
    LikesFake::new().assert_unliked(&ModelRef::new("post", 1_i64), None, None);
}

#[test]
#[should_panic(expected = "Expected a reaction to be recorded for the model, but none was.")]
fn assert_reacted_fails_without_a_react() {
    LikesFake::new().assert_reacted(&ModelRef::new("post", 1_i64), None, None);
}

#[laravel::test(app = common::create)]
async fn the_negative_assertions_fail_after_a_write(app: Application) -> laravel::Result<()> {
    let fake = swap(&app);
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, None).await?;
    ada.unlike(&post, None).await?;
    ada.react(&post, None).await?;
    let post_ref = ModelRef::of(&post);

    let checks: [Check; 4] = [
        ("Expected no like to be recorded for the model, but one was.", {
            let fake = fake.clone();
            let post_ref = post_ref.clone();
            Box::new(move || fake.assert_not_liked(&post_ref))
        }),
        ("Expected no likes to be recorded, but some were.", {
            let fake = fake.clone();
            Box::new(move || fake.assert_nothing_liked())
        }),
        ("Expected no unlikes to be recorded, but some were.", {
            let fake = fake.clone();
            Box::new(move || fake.assert_nothing_unliked())
        }),
        ("Expected no reactions to be recorded, but some were.", {
            let fake = fake.clone();
            Box::new(move || fake.assert_nothing_reacted())
        }),
    ];
    for (message, check) in checks {
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)).err();
        let text = panic
            .as_ref()
            .and_then(|panic| {
                panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
            })
            .unwrap_or_default();
        assert!(text.contains(message), "{text}");
    }
    Ok(())
}
