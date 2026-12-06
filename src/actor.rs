//! Who acts when a call names no actor (the PHP `likes.actor_resolver`).
//!
//! A package can't read the host's `Auth<User>`, so the acting model comes from a resolver in
//! the container. The default, [`ContextActor`], reads the reference a host's auth middleware
//! stores with [`set_actor`]; it lives for that request, command or job only and never follows
//! it into a queued job (PHP jobs have no `auth()->user()` either). A job that acts for someone
//! carries the actor itself and names it (`likes_as(&actor)`). A host with another source binds
//! its own [`ResolveActor`] in `with_services`.

use std::sync::{Arc, Mutex, PoisonError};

use laravel::container::Registrar;
use laravel::context::Context;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::{LikesError, Result};

/// The context's actor slot: one per request, command or job, never copied into a job.
#[derive(Debug, Default)]
struct ActorSlot(Mutex<Option<ModelRef>>);

async fn slot() -> Option<Arc<ActorSlot>> {
    Context::current()?;
    Some(laravel::once(|| async { Arc::new(ActorSlot::default()) }).await)
}

/// Resolves the acting model, or `None` for a guest.
#[async_trait]
pub trait ResolveActor: Send + Sync {
    /// The actor of the current request, job or command.
    async fn resolve(&self) -> laravel::Result<Option<ModelRef>>;
}

/// The default resolver: the reference stored by [`set_actor`] for the current context.
#[derive(Debug, Clone, Copy, Default)]
pub struct ContextActor;

#[async_trait]
impl ResolveActor for ContextActor {
    async fn resolve(&self) -> laravel::Result<Option<ModelRef>> {
        Ok(match slot().await {
            Some(slot) => slot.0.lock().unwrap_or_else(PoisonError::into_inner).clone(),
            None => None,
        })
    }
}

/// Makes `actor` the actor of the current request, command or job (call it from your auth
/// middleware). It never reaches logs and never follows the request into a queued job. Outside
/// an application context it does nothing.
pub async fn set_actor(actor: ModelRef) {
    if let Some(slot) = slot().await {
        *slot.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(actor);
    }
}

/// Forgets the actor set by [`set_actor`] (a guest from now on).
pub async fn clear_actor() {
    if let Some(slot) = slot().await {
        *slot.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

pub(crate) fn register_default(app: &mut Registrar) {
    app.instance_as(Arc::new(ContextActor) as Arc<dyn ResolveActor>);
}

/// `explicit`, or the resolver's actor. `None` for a guest.
pub(crate) async fn resolve(explicit: Option<ModelRef>) -> Result<Option<ModelRef>> {
    if explicit.is_some() {
        return Ok(explicit);
    }
    let resolved = match package_toolkit_for_rust_laravel::app::resolve::<dyn ResolveActor>().await {
        Ok(resolver) => resolver.resolve().await?,
        Err(_) => ContextActor.resolve().await?,
    };
    Ok(resolved)
}

/// `explicit`, or the resolver's actor; a write without one fails.
pub(crate) async fn require(explicit: Option<ModelRef>) -> Result<ModelRef> {
    resolve(explicit).await?.ok_or(LikesError::NoAuthenticatedActor)
}
