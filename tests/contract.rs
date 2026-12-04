//! The PHP twin's contract fixtures: the likes table and the wire shapes, byte for byte.

mod common;

use common::{Actor, Post};
use laravel::broadcast::{self, BroadcastFake};
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{GivesLikes, HasLikes, LikeResource, likes_as, scopes};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Value, json};

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the PostgreSQL leg checks behaviour only.
    if laravel::db::default_connection()?.driver() != laravel::db::Driver::Sqlite
        || common::primary_key_type() != "bigint"
    {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(common::DIR, "contract/schema.sqlite.json", &["likes"])
        .await
}

const NAMES: [&str; 3] = ["like.created", "like.removed", "reaction.changed"];

/// The broadcasts recorded since the last call, in the order the scenario sent them (each step
/// sends at most one, so a step's broadcast is the one whose name gained a record).
fn drain(broadcasts: &BroadcastFake, seen: &mut [usize; 3], events: &mut Vec<Value>) {
    for (index, name) in NAMES.iter().enumerate() {
        let recorded = broadcasts.broadcast_named(name);
        for broadcast in recorded.iter().skip(seen[index]) {
            events.push(json!({
                "event": broadcast.name,
                "channel": broadcast.channels.first().cloned().unwrap_or_default(),
                "payload": broadcast.payload,
            }));
        }
        seen[index] = recorded.len();
    }
}

struct Base {
    like: i64,
    actor: i64,
    post: i64,
}

/// Ids relative to the scenario's first like, actor and post (the PostgreSQL leg keeps counting
/// across tests).
fn normalise(value: &mut Value, base: &Base) {
    let shift = |value: &mut Value, by: i64| {
        if let Some(id) = value.as_i64() {
            *value = json!(id - by + 1);
        }
    };
    if let Some(events) = value.get_mut("events").and_then(Value::as_array_mut) {
        for event in events {
            if let Some(payload) = event.get_mut("payload") {
                for (key, by) in [
                    ("like_id", base.like),
                    ("actor_id", base.actor),
                    ("likeable_id", base.post),
                ] {
                    if let Some(id) = payload.get_mut(key) {
                        shift(id, by);
                    }
                }
            }
            let likeable = event["payload"]["likeable_id"].clone();
            if let Some(channel) = event.get_mut("channel")
                && let Some(name) = channel.as_str()
                && let Some((prefix, _)) = name.rsplit_once('.')
            {
                *channel = json!(format!("{prefix}.{likeable}"));
            }
        }
    }
    for order in ["like_score_order", "trending_order"] {
        if let Some(ids) = value.get_mut(order).and_then(Value::as_array_mut) {
            for id in ids.iter_mut() {
                shift(id, base.post);
            }
        }
    }
}

#[laravel::test(app = common::create_broadcasting)]
async fn the_wire_shapes_match_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden comes from bigint keys: a ULID or UUID `like_id` is a string.
    if common::primary_key_type() != "bigint" {
        return Ok(());
    }
    let broadcasts = broadcast::fake();
    let mut seen = [0; 3];
    let mut events = Vec::new();

    let ada = create!(Actor {}).await?;
    let bob = create!(Actor {}).await?;
    let cyd = create!(Actor {}).await?;
    let first = create!(Post {}).await?;
    let second = create!(Post {}).await?;
    let third = create!(Post {}).await?;

    ada.like(&first, None).await?;
    drain(&broadcasts, &mut seen, &mut events);
    bob.like(&first, Some("love")).await?;
    drain(&broadcasts, &mut seen, &mut events);
    ada.react(&first, Some("wow")).await?;
    drain(&broadcasts, &mut seen, &mut events);
    bob.unlike(&first, Some("love")).await?;
    drain(&broadcasts, &mut seen, &mut events);
    cyd.like(&first, None).await?;
    drain(&broadcasts, &mut seen, &mut events);
    ada.like(&second, Some("love")).await?;
    drain(&broadcasts, &mut seen, &mut events);

    let invalid = match likes_as(&ada).reaction("angry").like(&first).await {
        Err(error) => error.to_string(),
        Ok(_) => panic!("an unknown reaction type is refused"),
    };

    let like_score: Vec<i64> = Post::query()
        .order_by(scopes::like_score::<Post>(None)?.desc())
        .order_by(Post::id.asc())
        .get()
        .await?
        .iter()
        .map(|post| post.id)
        .collect();
    let trending: Vec<i64> = Post::query()
        .order_by(scopes::trending_score::<Post>(None)?.desc())
        .order_by(Post::id.asc())
        .get()
        .await?
        .iter()
        .map(|post| post.id)
        .collect();

    let mut actual = json!({
        "summary": first.reaction_summary(Some(ModelRef::of(&ada))).await?,
        "guest_summary": third.reaction_summary(None).await?,
        "like_resource": first.to_like_array(Some(ModelRef::of(&ada))).await?,
        "guest_like_resource": LikeResource::from(third.reaction_summary(None).await?),
        "counts": {
            "first": first.likes_count(None).await?,
            "first_wow": first.likes_count(Some("wow")).await?,
            "second": second.likes_count(None).await?,
        },
        "like_score_order": like_score,
        "trending_order": trending,
        "events": events,
        "errors": {
            "invalid_reaction_type": invalid,
        },
    });
    // The scenario's first broadcast carries its first like.
    let base = Base {
        like: actual["events"][0]["payload"]["like_id"].as_i64().unwrap_or(1),
        actor: ada.id,
        post: first.id,
    };
    normalise(&mut actual, &base);
    testing_for_rust_laravel::json::assert_no_class_names(&actual);
    testing_for_rust_laravel::goldens::assert_json_matches(common::DIR, "contract/wire.json", &actual);
    Ok(())
}
