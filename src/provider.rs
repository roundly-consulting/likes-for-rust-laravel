//! The service provider: config, the API, the actor resolver and the migration.

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use package_toolkit_for_rust_laravel::reference;

use crate::actor;
use crate::config::LikesConfig;
use crate::contract::LikesApi;
use crate::error::LikesError;
use crate::manager::LikesManager;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the package: its config, the [`LikesApi`], the default
/// [`ResolveActor`](crate::ResolveActor) and the `likes` migration. The settings are checked at
/// boot, so a typo stops the boot.
#[derive(Debug, Clone, Copy, Default)]
pub struct LikesServiceProvider;

impl ServiceProvider for LikesServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        reference::register_default(app);
        app.instance_as(Arc::new(LikesManager) as Arc<dyn LikesApi>);
        actor::register_default(app);
        if app.config().section::<LikesConfig>().run_migrations {
            app.migrations().add(migrations());
        }
    }

    // The trait's method is async; checking the settings needs no await.
    #[allow(clippy::unused_async_trait_impl)]
    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        app.config()
            .section::<LikesConfig>()
            .validate()
            .map_err(LikesError::InvalidConfiguration)?;
        Ok(())
    }
}
