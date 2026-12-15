//! The package's events, with the PHP twin's names and fields, and their opt-in broadcasts.
//!
//! They broadcast only with `LIKES_BROADCAST=true`, on `{prefix}.{likeable morph}.{id}` as a
//! private, public or presence channel (`LIKES_BROADCAST_CHANNEL_TYPE`). The payload is ids and
//! the reaction only, each model typed by its morph name, never a type path: the actor's whole
//! model would otherwise reach every subscriber of the likeable's channel.

use laravel::broadcast::{Broadcast, Channel};
use laravel::event::Event;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Map, Value, json};

use crate::config::{ChannelType, LikesConfig};
use crate::models::Like;

/// An actor's like became active: created, or restored after an unlike (`like.created`).
#[derive(Debug, Clone, Event)]
#[event(broadcast)]
pub struct Liked {
    /// Who reacted.
    pub actor: ModelRef,
    /// What they reacted to.
    pub likeable: ModelRef,
    /// The reaction type (the PHP `type`).
    pub reaction: String,
    /// The row.
    pub like: Like,
}

/// An actor's like was removed (`like.removed`).
#[derive(Debug, Clone, Event)]
#[event(broadcast)]
pub struct Unliked {
    /// Who reacted.
    pub actor: ModelRef,
    /// What they reacted to.
    pub likeable: ModelRef,
    /// The reaction type (the PHP `type`).
    pub reaction: String,
    /// The row.
    pub like: Like,
}

/// An actor switched an existing reaction in place, such as like → love
/// (`reaction.changed`). It carries both types, so a listener can follow the switch without
/// counting a separate unlike and like.
#[derive(Debug, Clone, Event)]
#[event(broadcast)]
pub struct ReactionChanged {
    /// Who reacted.
    pub actor: ModelRef,
    /// What they reacted to.
    pub likeable: ModelRef,
    /// The previous type.
    pub from: String,
    /// The new type.
    pub to: String,
    /// The row, now of type `to`.
    pub like: Like,
}

/// The channel for `likeable`: `{prefix}.{morph}.{id}`, a PHP class morph dotted
/// (`App\Models\Post` → `App.Models.Post`), as the PHP twin and Laravel's model broadcasting
/// name it.
pub(crate) fn channel(likeable: &ModelRef) -> laravel::Result<Channel> {
    let config = LikesConfig::current();
    let name = format!(
        "{}.{}.{}",
        config.channel_prefix(),
        likeable.kind.replace('\\', "."),
        likeable.id
    );
    match config.broadcast_channel_type {
        ChannelType::Public => Channel::public(name),
        ChannelType::Presence => Channel::presence(name),
        ChannelType::Private => Channel::private(name),
    }
}

fn ids(actor: &ModelRef, likeable: &ModelRef, like: &Like) -> Map<String, Value> {
    let mut payload = Map::new();
    payload.insert("like_id".to_owned(), json!(like.id));
    payload.insert("actor_type".to_owned(), json!(basename(&actor.kind)));
    payload.insert("actor_id".to_owned(), json!(actor.id));
    payload.insert("likeable_type".to_owned(), json!(basename(&likeable.kind)));
    payload.insert("likeable_id".to_owned(), json!(likeable.id));
    payload
}

/// A morph's class basename (`App\Models\User` → `User`), so no PHP class name goes over the
/// wire; a morph-map alias stays as it is.
fn basename(morph: &str) -> &str {
    morph.rsplit('\\').next().unwrap_or(morph)
}

fn enabled() -> bool {
    LikesConfig::current().broadcast
}

impl Broadcast for Liked {
    fn broadcast_on(&self) -> laravel::Result<Vec<Channel>> {
        Ok(vec![channel(&self.likeable)?])
    }

    fn broadcast_as(&self) -> &'static str {
        "like.created"
    }

    fn broadcast_with(&self) -> laravel::Result<Value> {
        let mut payload = ids(&self.actor, &self.likeable, &self.like);
        payload.insert("type".to_owned(), json!(self.reaction));
        Ok(Value::Object(payload))
    }

    fn broadcast_when(&self) -> bool {
        enabled()
    }
}

impl Broadcast for Unliked {
    fn broadcast_on(&self) -> laravel::Result<Vec<Channel>> {
        Ok(vec![channel(&self.likeable)?])
    }

    fn broadcast_as(&self) -> &'static str {
        "like.removed"
    }

    fn broadcast_with(&self) -> laravel::Result<Value> {
        let mut payload = ids(&self.actor, &self.likeable, &self.like);
        payload.insert("type".to_owned(), json!(self.reaction));
        Ok(Value::Object(payload))
    }

    fn broadcast_when(&self) -> bool {
        enabled()
    }
}

impl Broadcast for ReactionChanged {
    fn broadcast_on(&self) -> laravel::Result<Vec<Channel>> {
        Ok(vec![channel(&self.likeable)?])
    }

    fn broadcast_as(&self) -> &'static str {
        "reaction.changed"
    }

    fn broadcast_with(&self) -> laravel::Result<Value> {
        let mut payload = ids(&self.actor, &self.likeable, &self.like);
        payload.insert("from".to_owned(), json!(self.from));
        payload.insert("to".to_owned(), json!(self.to));
        Ok(Value::Object(payload))
    }

    fn broadcast_when(&self) -> bool {
        enabled()
    }
}
