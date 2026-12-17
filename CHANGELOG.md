# Changelog

All notable changes to `likes-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and package-toolkit 0.2.
- **Breaking:** with `ulid-keys` / `ulid-ids`, `HostKey` and `LikeId` are `laravel::str::Ulid` (the
  toolkit's `LowerUlid` is gone). They still store and print lower case, as PHP's `HasUlids`.
- **Breaking:** with `ulid-keys`, a ULID host key spelled in mixed case now reads as that key (the
  framework parser accepts any case); it used to match no row.

## 0.1.0 - 2026-12-16

### Added

- Likes on any model through `GivesLikes` / `HasLikes`, `likes_as(&actor)`, `likes_for(&model)`
  and the `LikesApi` contract: idempotent, race-safe like, unlike, toggle and bulk writes that
  soft-delete and restore one row per actor, likeable and reaction type.
- Typed reactions from `LIKES_REACTIONS`, and `react` / `switch_reaction` keeping exactly one
  active reaction per actor and likeable.
- Reaction summaries (counts, total, top, the viewer's reaction) and `LikeResource`, in the PHP
  twin's JSON shapes.
- Query scopes for host models: `liked_by`, `not_liked_by`, `likes_count`, `like_score`
  (`LIKES_WEIGHTS`), `trending_score` (window, multiplier, per-driver SQL overrides), `is_liked`,
  `liked_reaction` and `liked_items`, plus the batch reads `like_counts` and `liked_states`.
- `Liked`, `Unliked` and `ReactionChanged` events with opt-in broadcasts on
  `{prefix}.{morph}.{id}` (private, public or presence) carrying ids only.
- The acting model from `set_actor` (hidden context) or a host `ResolveActor`.
- `LikesFake`, which still performs every write and records it for the `assert_*` helpers.
- The `likes` migration, `Like` model and `LikeFactory`; ULID or UUID row keys with the
  `ulid-ids` / `uuid-ids` features.
- UUID or ULID actor and likeable keys (`LIKES_KEY_TYPE=uuid|ulid`) with the `uuid-keys` /
  `ulid-keys` features; `HostKey` and `key_type()` name the build's key type.
- `ModelRef`, `RefKey` and `async_trait` are re-exported, so hosts need no toolkit line.

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
- With `ulid-keys` / `ulid-ids`, ULIDs are the toolkit's `LowerUlid`: `actor_id`, `likeable_id` and
  `likes.id` are bound and stored lower case, as PHP's `HasUlids` writes them, so rows the PHP twin
  wrote match on PostgreSQL and SQLite.
- `liked_items::<M>()` takes an `M: SoftDeletable` (re-exported from the toolkit) and leaves trashed
  models out, as PHP's `likedItems` relation does under `SoftDeletes`.
- `set_actor` / `clear_actor` are async and hold the actor for the current request, command or
  job only; it no longer follows a request into its queued jobs (as in PHP). Outside an
  application context they do nothing instead of panicking.
- `LikeData` fields are private: build it with `LikeData::new`, read it with `actor()`,
  `likeable()` and `reaction()`.
- `likes_given()` / `likes_received()` return `Result` and refuse a key the build can't store.
- A canonical string key (`"5"`) is the integer key; a non-canonical one (`"05"`, `"+5"`, `" 5"`)
  is refused with `UnsupportedKey`.
- `Window::span()` returns `Option<Span>`.

### Fixed

- `likes()` returns an error outside a running application, and `LikesConfig::current()` gives the
  defaults there, instead of panicking.

- A trending window past what jiff holds (`LIKES_TRENDING_WINDOW="20000 years"`) no longer panics;
  it counts every reaction as recent.
- A key written another way (`"5"`, an upper-case UUID or ULID) is stored, broadcast and
  recorded by the fake in its canonical form, and `like_counts` / `liked_states` answer under the
  caller's own reference.
- A PHP class morph (`App\Models\Post`) broadcasts on a dotted channel (`likes.App.Models.Post.5`) with
  class-basename `*_type` keys, as the PHP twin, instead of failing after the write.
- The boot refuses a channel prefix a broadcast channel can't carry, a reaction type longer than the
  64-character column, and weights or multipliers the scores' `DECIMAL(20,10)` can't hold.
- The README example names the reactions it uses (`LIKES_REACTIONS`) and imports `scopes`.
