<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/likes-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=likes-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/likes-for-rust-laravel/main/art/hero.png" alt="Likes for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/likes-for-rust-laravel"><img src="https://img.shields.io/crates/v/likes-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/likes-for-rust-laravel"><img src="https://img.shields.io/docsrs/likes-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/likes-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/likes-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/likes-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/likes-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=likes-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Likes for Rust Laravel

Likes and reactions for Laravel Rust models: race-safe likes and toggles, typed reactions with
one-reaction switching, per-type summaries, weighted and trending ranking, and opt-in broadcasts.
The twin of `likes-for-laravel`, sharing its table and wire formats.

## Installation

Requires Rust 1.99 and Laravel Rust 0.3.

```bash
cargo add likes-for-rust-laravel
```

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql`
or `database-sqlite`) completes the build. Models keyed by UUID or ULID take the `uuid-keys` /
`ulid-keys` feature in your `Cargo.toml`.

## Usage

Register the provider and let models give and receive likes. Only `like` is allowed until you
list more reaction types: `LIKES_REACTIONS=like,love,wow` in `.env` for this example.

```rust
use laravel::Application;
use likes_for_rust_laravel::{GivesLikes, HasLikes, LikesServiceProvider, ModelRef, likes_as, likes_for, scopes};

Application::configure().with_providers(|providers| {
    providers.add(LikesServiceProvider);
});

impl GivesLikes for User {}
impl HasLikes for Post {}
```

Like, react and read:

```rust
ada.like(&post, None).await?;                       // true; liking again is a no-op
ada.react(&post, Some("love")).await?;              // one active reaction: like → love
likes_as(&bob).reaction("wow").toggle(&post).await?; // the builder, as any actor

likes_for(&post).count(None).await?;                // 2
post.is_liked_by(&ada, Some("love")).await?;        // true
post.reaction_summary(Some(ModelRef::of(&ada))).await?.to_array();
// {"total":2,"counts":{"love":1,"wow":1},"top":"love","viewer":"love"}
```

Rank a feed in one query:

```rust
let trending = Post::query()
    .order_by(scopes::trending_score::<Post>(None)?.desc())
    .get()
    .await?;
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/likes-for-rust-laravel](https://roundly-consulting.com/open-source/docs/likes-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=likes-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=likes-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=likes-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
