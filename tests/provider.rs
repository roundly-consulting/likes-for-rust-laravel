//! The provider's seams: a host's own actor resolver, and the migration switch.

mod common;

use std::sync::Arc;

use common::{Actor, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{ContextActor, HasLikes, LikeRequest, ResolveActor, likes};
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

struct FirstActor;

#[async_trait]
impl ResolveActor for FirstActor {
    async fn resolve(&self) -> laravel::Result<Option<ModelRef>> {
        Ok(Actor::query().first().await?.map(|actor| ModelRef::of(&actor)))
    }
}

#[laravel::test(app = common::create)]
async fn a_host_resolver_names_the_actor(app: Application) -> laravel::Result<()> {
    app.swap_as(Arc::new(FirstActor) as Arc<dyn ResolveActor>);
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;

    likes().await?.like(LikeRequest::new(ModelRef::of(&post))).await?;

    assert!(post.is_liked_by(&ada, None).await?);
    assert_eq!(ContextActor.resolve().await?, None);
    Ok(())
}

fn create_without_migrations() -> Application {
    common::configure_with(&[("LIKES_RUN_MIGRATIONS", "false")]).create()
}

#[laravel::test(app = create_without_migrations)]
async fn the_migration_can_be_left_to_the_host(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = create!(Post {}).await?;
    assert!(post.likes_count(None).await.is_err());
    Ok(())
}
