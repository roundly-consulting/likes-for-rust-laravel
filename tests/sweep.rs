//! Fleet sweep: canonical integer keys, and no panics outside a running application.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use common::{Actor, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{LikeData, LikeRequest, LikesConfig, LikesError, ModelRef, likes};
use package_toolkit_for_rust_laravel::app::NoApplication;

#[laravel::test(app = common::create)]
async fn a_canonical_string_key_is_the_integer_key(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    let written = ModelRef::new("PostTestModel", post.id.to_string());
    assert!(
        likes()
            .await?
            .like(LikeRequest::new(written.clone()).actor(ModelRef::of(&ada)))
            .await?
    );
    assert_eq!(likes().await?.count(&ModelRef::of(&post), None).await?, 1);
    assert_eq!(likes().await?.count(&written, None).await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_non_canonical_integer_key_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = create!(Actor {}).await?;
    let post = create!(Post {}).await?;
    for spelling in [
        format!("0{}", post.id),
        format!("+{}", post.id),
        format!(" {}", post.id),
    ] {
        let written = ModelRef::new("PostTestModel", spelling.clone());
        let error = likes()
            .await?
            .like(LikeRequest::new(written.clone()).actor(ModelRef::of(&ada)))
            .await
            .err();
        assert!(matches!(error, Some(LikesError::UnsupportedKey(_))), "{spelling:?}");
        assert!(
            LikeData::new(ModelRef::of(&ada), written.clone(), None).is_err(),
            "{spelling:?}"
        );
        assert!(likes().await?.count(&written, None).await.is_err(), "{spelling:?}");
    }
    Ok(())
}

#[tokio::test]
async fn the_helper_errors_outside_an_application() {
    let Err(LikesError::Framework(error)) = likes().await else {
        panic!("likes() outside an application must fail with the framework error");
    };
    assert!(error.downcast_ref::<NoApplication>().is_some());
}

#[test]
fn the_settings_outside_an_application_are_the_defaults() {
    assert_eq!(LikesConfig::current().key_type, "bigint");
}
