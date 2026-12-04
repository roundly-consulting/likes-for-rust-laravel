//! Who acts when a call names no actor (the PHP `likes.actor_resolver`).
//!
//! A package can't read the host's `Auth<User>`, so the acting model comes from a resolver in
//! the container. The default, [`ContextActor`], reads the reference a host's auth middleware
//! stores with [`set_actor`]; it travels with hidden context into queued jobs. A host with
//! another source binds its own [`ResolveActor`] in `with_services`.

use std::sync::Arc;

use laravel::container::Registrar;
use laravel::context::{self, Context};
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::{LikesError, Result};

const KEY: &str = "likes.actor";

/// Resolves the acting model, or `None` for a guest.
#[async_trait]
pub trait ResolveActor: Send + Sync {
    /// The actor of the current request, job or command.
    async fn resolve(&self) -> laravel::Result<Option<ModelRef>>;
}

/// The default resolver: the reference stored by [`set_actor`] in hidden context.
#[derive(Debug, Clone, Copy, Default)]
pub struct ContextActor;

#[async_trait]
impl ResolveActor for ContextActor {
    async fn resolve(&self) -> laravel::Result<Option<ModelRef>> {
        if Context::current().is_none() {
            return Ok(None);
        }
        Ok(context::get_hidden::<ModelRef>(KEY))
    }
}

/// Makes `actor` the actor of the current request (call it from your auth middleware). It is
/// hidden context, so it never reaches logs and follows the request into its jobs.
///
/// # Panics
///
/// Outside a request, job, command or test context.
pub fn set_actor(actor: ModelRef) {
    context::add_hidden(KEY, actor);
}

/// Forgets the actor set by [`set_actor`] (a guest from now on).
///
/// # Panics
///
/// Outside a request, job, command or test context.
pub fn clear_actor() {
    context::forget_hidden(KEY);
}

pub(crate) fn register_default(app: &mut Registrar) {
    app.instance_as(Arc::new(ContextActor) as Arc<dyn ResolveActor>);
}

/// `explicit`, or the resolver's actor. `None` for a guest.
pub(crate) async fn resolve(explicit: Option<ModelRef>) -> Result<Option<ModelRef>> {
    if explicit.is_some() {
        return Ok(explicit);
    }
    let resolved = match laravel::resolve::<dyn ResolveActor>().await {
        Ok(resolver) => resolver.resolve().await?,
        Err(_) => ContextActor.resolve().await?,
    };
    Ok(resolved)
}

/// `explicit`, or the resolver's actor; a write without one fails.
pub(crate) async fn require(explicit: Option<ModelRef>) -> Result<ModelRef> {
    resolve(explicit).await?.ok_or(LikesError::NoAuthenticatedActor)
}
