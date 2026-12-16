//! Likes, unlikes, toggles and bulk writes: idempotent, one event per real change.

mod common;

use common::{Actor, Comment, Post};
use laravel::event;
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{
    BulkLikeRequest, GivesLikes, HasLikes, Like, LikeData, LikeRequest, Liked, LikesError, Unliked, clear_actor, likes,
    likes_as, likes_for, set_actor,
};
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

#[laravel::test(app = common::create)]
async fn a_like_is_idempotent_and_fires_once(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<Liked>();
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;

    assert!(ada.like(&post, None).await?);
    assert!(ada.like(&post, None).await?);

    events.assert_dispatched_times::<Liked>(1);
    assert_eq!(post.likes_count(None).await?, 1);
    assert!(ada.has_liked(&post, None).await?);
    assert!(post.has_been_liked_by(&ada, None).await?);
    assert_eq!(Like::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_unlike_soft_deletes_and_a_relike_restores_the_same_row(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<Liked>().only::<Unliked>();
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;

    ada.like(&post, None).await?;
    let id = ada.likes_given()?.first().await?.map(|like| like.id);
    assert!(!ada.unlike(&post, None).await?);
    assert!(!ada.unlike(&post, None).await?);
    assert_eq!(post.likes_count(None).await?, 0);
    assert!(!ada.has_liked(&post, None).await?);
    let removed = Like::query().filter(Like::only_trashed()).count().await?;
    assert_eq!(removed, 1);

    ada.like(&post, None).await?;
    assert_eq!(ada.likes_given()?.first().await?.map(|like| like.id), id);
    assert_eq!(Like::query().count().await?, 1);
    events.assert_dispatched_times::<Liked>(2);
    events.assert_dispatched_times::<Unliked>(1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_toggle_flips_the_state(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let comment = create!(Comment {}).await?;

    assert!(ada.toggle_like(&comment, None).await?);
    assert!(comment.is_liked_by(&ada, None).await?);
    assert!(!ada.toggle_like(&comment, None).await?);
    assert!(!comment.is_liked_by(&ada, None).await?);
    assert!(likes_as(&ada).toggle(&comment).await?);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn typed_likes_coexist_and_count_by_type(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;

    ada.like(&post, None).await?;
    ada.like(&post, Some("love")).await?;

    assert_eq!(post.likes_count(None).await?, 2);
    assert_eq!(post.likes_count(Some("love")).await?, 1);
    assert_eq!(likes_for(&post).count(Some("wow")).await?, 0);
    assert!(likes_as(&ada).reaction("love").has(&post).await?);
    assert!(!likes_as(&ada).reaction("wow").has(&post).await?);
    assert!(likes_for(&post).liked_by(&ModelRef::of(&ada), Some("love")).await?);

    ada.unlike(&post, Some("love")).await?;
    assert!(post.has_been_liked_by(&ada, None).await?);
    assert!(!post.has_been_liked_by(&ada, Some("love")).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn likes_stay_on_their_own_model_type(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    // The same key on another type (sequences differ per table, so set it).
    let comment = create!(Comment { id: post.id }).await?;

    ada.like(&post, None).await?;

    assert_eq!(post.likes_count(None).await?, 1);
    assert_eq!(comment.likes_count(None).await?, 0);
    assert_eq!(post.likes_received()?.count().await?, 1);
    assert_eq!(comment.likes_received()?.count().await?, 0);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn an_unknown_reaction_type_is_refused_with_422(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;

    let error = ada.like(&post, Some("angry")).await.err();
    let Some(error) = error else {
        panic!("refused");
    };
    assert!(matches!(error, LikesError::InvalidReactionType { .. }));
    assert_eq!(
        error.to_string(),
        "The reaction type [angry] is not allowed. Allowed types: [like, love, wow]."
    );
    assert_eq!(laravel::Error::from(error).status(), 422);
    assert!(post.likes_count(Some("angry")).await.is_err());
    assert_eq!(Like::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_write_without_an_actor_is_refused_with_401(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = create!(Post {}).await?;

    let error = likes().await?.like(LikeRequest::new(ModelRef::of(&post))).await.err();
    let Some(error) = error else {
        panic!("refused");
    };
    assert!(matches!(error, LikesError::NoAuthenticatedActor));
    assert!(error.to_string().contains("set_actor"));
    assert_eq!(laravel::Error::from(error).status(), 401);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_context_actor_acts_when_none_is_named(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;

    set_actor(ModelRef::of(&ada)).await;
    assert!(likes().await?.like(LikeRequest::new(ModelRef::of(&post))).await?);
    assert!(post.is_liked_by(&ada, None).await?);
    assert_eq!(
        likes_for(&post).summary(None).await?.viewer_reaction.as_deref(),
        Some("like")
    );

    clear_actor().await;
    assert_eq!(likes_for(&post).summary(None).await?.viewer_reaction, None);
    assert!(likes().await?.has(LikeRequest::new(ModelRef::of(&post))).await.is_err());
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn bulk_writes_cover_every_likeable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<Liked>().only::<Unliked>();
    let ada = create!(Actor {}).await?;
    let first = create!(Post {}).await?;
    let second = create!(Post {}).await?;

    ada.like_many(&[first.clone(), second.clone()], Some("love")).await?;
    ada.like_many(&[first.clone(), second.clone()], Some("love")).await?;
    assert!(first.is_liked_by(&ada, Some("love")).await?);
    assert!(second.is_liked_by(&ada, Some("love")).await?);
    events.assert_dispatched_times::<Liked>(2);

    ada.unlike_many(std::slice::from_ref(&first), Some("love")).await?;
    assert!(!first.is_liked_by(&ada, Some("love")).await?);
    events.assert_dispatched_times::<Unliked>(1);

    likes_as(&ada).like_many([ModelRef::of(&first)]).await?;
    likes_as(&ada).unlike_many([ModelRef::of(&first)]).await?;
    let api = likes().await?;
    api.like_many(
        BulkLikeRequest::new([ModelRef::of(&first)])
            .actor(ModelRef::of(&ada))
            .reaction("wow"),
    )
    .await?;
    assert!(first.is_liked_by(&ada, Some("wow")).await?);
    api.unlike_many(
        BulkLikeRequest::new([ModelRef::of(&first)])
            .actor(ModelRef::of(&ada))
            .reaction("wow"),
    )
    .await?;
    assert!(!first.is_liked_by(&ada, Some("wow")).await?);
    assert!(
        api.like_many(BulkLikeRequest::new([ModelRef::of(&first)]))
            .await
            .is_err()
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn liked_items_lists_each_liked_model_once(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let first = create!(Post {}).await?;
    let second = create!(Post {}).await?;
    let comment = create!(Comment {}).await?;
    create!(Post {}).await?;

    ada.like(&first, None).await?;
    ada.like(&second, None).await?;
    ada.like(&comment, None).await?;
    ada.unlike(&second, None).await?;

    let posts = ada.liked_items::<Post>(None)?.get().await?;
    assert_eq!(posts.iter().map(|post| post.id).collect::<Vec<_>>(), vec![first.id]);
    assert_eq!(ada.liked_items::<Comment>(None)?.count().await?, 1);
    assert_eq!(ada.likes_given()?.count().await?, 2);
    Ok(())
}

/// Q25: a trashed likeable drops out of `liked_items`, as PHP's `morphedByMany` applies the related
/// model's `SoftDeletes` scope.
#[laravel::test(app = common::create)]
async fn liked_items_hides_a_trashed_likeable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let kept = create!(Post {}).await?;
    let trashed = create!(Post {}).await?;
    ada.like(&kept, None).await?;
    ada.like(&trashed, None).await?;
    laravel::db::default_connection()?
        .query(laravel::db::AssertSqlSafe(format!(
            "update posts set deleted_at = CURRENT_TIMESTAMP where id = {}",
            trashed.id
        )))
        .statement()
        .await?;

    let posts = ada.liked_items::<Post>(None)?.get().await?;
    assert_eq!(posts.iter().map(|post| post.id).collect::<Vec<_>>(), vec![kept.id]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_string_key_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let uuid = ModelRef::new("document", RefKey::String("0190a".to_owned()));

    let error = likes()
        .await?
        .like(LikeRequest::new(uuid.clone()).actor(ModelRef::of(&ada)))
        .await
        .err();
    assert!(matches!(error, Some(LikesError::UnsupportedKey(_))));
    assert!(LikeData::new(uuid.clone(), ModelRef::of(&ada), None).is_err());
    assert!(likes().await?.count(&uuid, None).await.is_err());
    let error = laravel::Error::from(LikesError::UnsupportedKey(uuid));
    assert_eq!(error.status(), 422);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_like_model_reads_its_references(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, None).await?;

    let Some(like) = post.likes_received()?.first().await? else {
        panic!("a like");
    };
    assert_eq!(like.actor(), ModelRef::of(&ada));
    assert_eq!(like.likeable(), ModelRef::of(&post));
    assert!(!like.trashed());
    let made = Like::factory()
        .for_actor(&ModelRef::of(&ada))
        .for_likeable(&ModelRef::of(&post))
        .of_type("love")
        .trashed()
        .create()
        .await?;
    assert!(made.trashed());
    assert_eq!(made.reaction, "love");
    Ok(())
}

/// Q28: a ULID `likes.id` is stored lower case, as PHP's `HasUlids` writes it.
#[cfg(feature = "ulid-ids")]
#[laravel::test(app = common::create)]
async fn a_ulid_like_id_is_stored_lower_case(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    ada.like(&post, None).await?;
    let stored: Vec<String> = laravel::db::table("likes").select(["id"]).pluck("id").await?;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0], stored[0].to_lowercase());
    let row = Like::query().first().await?.expect("the like row");
    assert_eq!(row.id.to_string(), stored[0]);
    Ok(())
}
