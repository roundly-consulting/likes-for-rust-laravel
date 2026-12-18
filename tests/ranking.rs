//! Scopes and ranking: filters, counts, weighted scores, trending and the viewer's state.

mod common;

use common::{Actor, Comment, Post};
use laravel::db::{self, col};
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{GivesLikes, LikedState, like_counts, liked_states, scopes};
use package_toolkit_for_rust_laravel::reference::ModelRef;

async fn ids(query: laravel::db::Builder<Post>) -> laravel::Result<Vec<i64>> {
    Ok(query.get().await?.into_iter().map(|post| post.id).collect())
}

async fn actors(count: usize) -> laravel::Result<Vec<Actor>> {
    let mut actors = Vec::new();
    for _ in 0..count {
        actors.push(create!(Actor {}).await?);
    }
    Ok(actors)
}

fn sqlite() -> laravel::Result<bool> {
    Ok(db::default_connection()?.driver() == db::Driver::Sqlite)
}

async fn score(expr: laravel::db::Expr, post: &Post) -> laravel::Result<Option<i64>> {
    db::table("posts")
        .select([expr.alias("score")])
        .filter(col("posts.id").eq(post.id))
        .value::<i64>("score")
        .await
}

#[laravel::test(app = common::create_reactions)]
async fn the_like_score_is_the_count_without_weights_and_weighted_with_them(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let crowd = actors(3).await?;
    let a = create!(Post {}).await?;
    let b = create!(Post {}).await?;
    crowd[0].like(&a, None).await?;
    crowd[1].like(&a, None).await?;
    crowd[2].like(&b, Some("love")).await?;

    // like:1, love:4 → b (4) above a (2).
    assert_eq!(
        ids(Post::query().order_by(scopes::like_score::<Post>(None)?.desc())).await?,
        [b.id, a.id]
    );
    assert_eq!(
        ids(Post::query().order_by(scopes::like_score::<Post>(None)?.asc())).await?,
        [a.id, b.id]
    );
    assert_eq!(
        ids(Post::query()
            .order_by(scopes::like_score::<Post>(Some("love"))?.desc())
            .limit(1))
        .await?,
        [b.id]
    );
    // The plain count puts a first.
    assert_eq!(
        ids(Post::query().order_by(scopes::likes_count::<Post>(None)?.desc())).await?,
        [a.id, b.id]
    );
    assert_eq!(score(scopes::likes_count::<Post>(None)?, &a).await?, Some(2));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_unweighted_score_counts_and_skips_removed_likes(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let crowd = actors(2).await?;
    let a = create!(Post {}).await?;
    let b = create!(Post {}).await?;
    crowd[0].like(&a, None).await?;
    crowd[1].like(&a, None).await?;
    crowd[1].unlike(&a, None).await?;
    crowd[0].like(&b, None).await?;

    if sqlite()? {
        assert_eq!(score(scopes::like_score::<Post>(None)?, &a).await?, Some(1));
        assert_eq!(score(scopes::like_score::<Post>(None)?, &b).await?, Some(1));
    }
    assert_eq!(score(scopes::likes_count::<Post>(None)?, &a).await?, Some(1));
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn trending_favours_recent_activity(app: Application) -> laravel::Result<()> {
    let crowd = actors(3).await?;
    let a = create!(Post {}).await?;
    let b = create!(Post {}).await?;
    let quiet = create!(Post {}).await?;
    let now = laravel::now().timestamp();

    app.travel_to(now - (30 * 24).hours());
    crowd[0].like(&a, None).await?;
    crowd[1].like(&a, None).await?;
    app.travel_to(now);
    crowd[2].like(&b, None).await?;

    // a: 2 stale (2); b: 1 recent (1 × 3 + 1 = 4).
    assert_eq!(
        ids(Post::query()
            .order_by(scopes::trending_score::<Post>(None)?.desc())
            .order_by(Post::id.asc()))
        .await?,
        [b.id, a.id, quiet.id]
    );
    assert_eq!(
        ids(Post::query()
            .order_by(scopes::trending_score::<Post>(Some("like"))?.desc())
            .limit(1))
        .await?,
        [b.id]
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn trending_without_weights_still_boosts_recent_likes(app: Application) -> laravel::Result<()> {
    let crowd = actors(3).await?;
    let a = create!(Post {}).await?;
    let b = create!(Post {}).await?;
    let now = laravel::now().timestamp();

    app.travel_to(now - (10 * 24).hours());
    crowd[0].like(&a, None).await?;
    crowd[1].like(&a, None).await?;
    app.travel_to(now);
    crowd[2].like(&b, None).await?;

    assert_eq!(
        ids(Post::query().order_by(scopes::trending_score::<Post>(None)?.desc())).await?,
        [b.id, a.id]
    );
    Ok(())
}

fn create_override() -> Application {
    common::configure_with(&[(
        "LIKES_TRENDING_DRIVER_EXPRESSIONS",
        r#"{"sqlite": "SUM(CASE WHEN created_at >= ? THEN 100 ELSE 1 END) + SUM(CASE WHEN created_at < ? THEN 10 ELSE 0 END)", "pgsql": "SUM(CASE WHEN created_at >= ? THEN 100 ELSE 1 END) + SUM(CASE WHEN created_at < ? THEN 10 ELSE 0 END)", "mysql": "SUM(CASE WHEN created_at >= ? THEN 100 ELSE 1 END) + SUM(CASE WHEN created_at < ? THEN 10 ELSE 0 END)", "sqlsrv": null}"#,
    )])
    .create()
}

#[laravel::test(app = create_override)]
async fn the_override_gets_the_cut_off_at_every_placeholder(app: Application) -> laravel::Result<()> {
    let crowd = actors(2).await?;
    let post = create!(Post {}).await?;
    crowd[0].like(&post, None).await?;
    crowd[1].like(&post, None).await?;

    assert_eq!(score(scopes::trending_score::<Post>(None)?, &post).await?, Some(200));
    app.travel((31 * 24).hours());
    assert_eq!(score(scopes::trending_score::<Post>(None)?, &post).await?, Some(22));
    Ok(())
}

fn create_other_driver_override() -> Application {
    common::configure_with(&[(
        "LIKES_TRENDING_DRIVER_EXPRESSIONS",
        r#"{"no-such-driver": "COUNT(*) * 1000"}"#,
    )])
    .create()
}

#[laravel::test(app = create_other_driver_override)]
async fn a_driver_without_an_override_keeps_the_portable_score(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let crowd = actors(2).await?;
    let post = create!(Post {}).await?;
    crowd[0].like(&post, None).await?;
    crowd[1].like(&post, None).await?;

    if sqlite()? {
        // 2 recent × 3 + 2.
        let portable: Option<f64> = db::table("posts")
            .select([scopes::trending_score::<Post>(None)?.alias("score")])
            .filter(col("posts.id").eq(post.id))
            .value::<f64>("score")
            .await?;
        assert_eq!(portable, Some(8.0));
    }
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn liked_by_filters_the_hosts_query(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let crowd = actors(2).await?;
    let (ada, bob) = (ModelRef::of(&crowd[0]), ModelRef::of(&crowd[1]));
    let a = create!(Post {}).await?;
    let b = create!(Post {}).await?;
    crowd[0].like(&a, Some("love")).await?;
    crowd[1].like(&b, None).await?;

    let liked = |actor, reaction| scopes::liked_by::<Post>(actor, reaction);
    assert_eq!(ids(Post::query().filter(liked(&ada, None)?)).await?, [a.id]);
    assert_eq!(
        ids(Post::query().filter(liked(&ada, Some("like"))?)).await?,
        Vec::<i64>::new()
    );
    assert_eq!(ids(Post::query().filter(liked(&bob, Some("like"))?)).await?, [b.id]);
    assert_eq!(
        ids(Post::query().filter(scopes::not_liked_by::<Post>(&ada, None)?)).await?,
        [b.id]
    );
    assert!(scopes::liked_by::<Post>(&ada, Some("angry")).is_err());
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn the_viewer_state_columns_follow_the_preference_order(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let crowd = actors(1).await?;
    let ada = ModelRef::of(&crowd[0]);
    let a = create!(Post {}).await?;
    let b = create!(Post {}).await?;
    crowd[0].like(&a, Some("wow")).await?;
    crowd[0].like(&a, Some("love")).await?;

    let rows: Vec<(i64, i64, Option<String>)> = db::table("posts")
        .select((
            "id",
            scopes::is_liked::<Post>(Some(&ada), None)?.alias("is_liked"),
            scopes::liked_reaction::<Post>(Some(&ada), None)?.alias("liked_reaction"),
        ))
        .order_by("id")
        .get()
        .await?;
    assert_eq!(rows, [(a.id, 1, Some("love".to_owned())), (b.id, 0, None)]);

    let guest: Vec<(i64, i64, Option<String>)> = db::table("posts")
        .select((
            "id",
            scopes::is_liked::<Post>(None, None)?.alias("is_liked"),
            scopes::liked_reaction::<Post>(None, None)?.alias("liked_reaction"),
        ))
        .order_by("id")
        .get()
        .await?;
    assert_eq!(guest, [(a.id, 0, None), (b.id, 0, None)]);

    let typed: Vec<(i64, i64, Option<String>)> = db::table("posts")
        .select((
            "id",
            scopes::is_liked::<Post>(Some(&ada), Some("wow"))?.alias("is_liked"),
            scopes::liked_reaction::<Post>(Some(&ada), Some("wow"))?.alias("liked_reaction"),
        ))
        .order_by("id")
        .get()
        .await?;
    assert_eq!(typed, [(a.id, 1, Some("wow".to_owned())), (b.id, 0, None)]);
    Ok(())
}

#[laravel::test(app = common::create_reactions)]
async fn batch_reads_cover_a_page_in_one_query(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let crowd = actors(2).await?;
    let ada = ModelRef::of(&crowd[0]);
    let a = create!(Post {}).await?;
    let b = create!(Post {}).await?;
    let c = create!(Comment {}).await?;
    crowd[0].like(&a, Some("wow")).await?;
    crowd[0].like(&a, Some("love")).await?;
    crowd[1].like(&a, None).await?;
    crowd[0].like(&c, None).await?;
    let page = [ModelRef::of(&a), ModelRef::of(&b), ModelRef::of(&c)];

    let counts = like_counts(&page, None).await?;
    assert_eq!(counts[&page[0]], 3);
    assert_eq!(counts[&page[1]], 0);
    assert_eq!(counts[&page[2]], 1);
    assert_eq!(like_counts(&page, Some("love")).await?[&page[0]], 1);
    assert!(like_counts(&[], None).await?.is_empty());

    let states = liked_states(&page, Some(ada.clone()), None).await?;
    assert_eq!(
        states[&page[0]],
        LikedState {
            is_liked: true,
            liked_reaction: Some("love".to_owned())
        }
    );
    assert_eq!(states[&page[1]], LikedState::default());
    assert!(states[&page[2]].is_liked);
    assert_eq!(
        liked_states(&page, Some(ada.clone()), Some("wow")).await?[&page[0]]
            .liked_reaction
            .as_deref(),
        Some("wow")
    );
    let guest = liked_states(&page, None, None).await?;
    assert!(guest.values().all(|state| !state.is_liked));
    assert!(liked_states(&[], Some(ada), None).await?.is_empty());
    Ok(())
}
