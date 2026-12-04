//! The ranking SQL (the PHP `TrendingScore`): a weighted reaction sum for the like score and a
//! recency-weighted hybrid for trending, both ANSI-portable over SQLite, MySQL and PostgreSQL.
//!
//! Every value is bound, never inlined. A bound parameter carries no type into an aggregate, so
//! every weight and the multiplier is cast: `DECIMAL(20,10)` is the one spelling all three
//! engines accept (bare `DECIMAL` is `(10,0)` on MySQL and would truncate fractional weights).

use std::fmt;
use std::str::FromStr;

use laravel::db::Raw;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::time::tz::TimeZone;
use laravel::time::{Span, Timestamp};

use crate::config::LikesConfig;

/// A recency window such as `7 days` or `1 week 12 hours` (the units PHP's `sub()` reads:
/// seconds, minutes, hours, days, weeks, months, years).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Window {
    years: i64,
    months: i64,
    weeks: i64,
    days: i64,
    hours: i64,
    minutes: i64,
    seconds: i64,
}

impl Window {
    /// The window as a calendar span, or `None` when jiff can't hold it (past about 20 000
    /// years in one unit).
    pub fn span(&self) -> Option<Span> {
        Span::new()
            .try_years(self.years)
            .and_then(|span| span.try_months(self.months))
            .and_then(|span| span.try_weeks(self.weeks))
            .and_then(|span| span.try_days(self.days))
            .and_then(|span| span.try_hours(self.hours))
            .and_then(|span| span.try_minutes(self.minutes))
            .and_then(|span| span.try_seconds(self.seconds))
            .ok()
    }

    /// The cut-off: `now` minus the window, in UTC (months and years by the calendar). A window
    /// reaching before the year 1000 (the earliest date every supported database stores) is
    /// the start of that year: every reaction counts as recent, as with Carbon's `sub()`.
    pub fn since(&self, now: Timestamp) -> Timestamp {
        let floor = earliest();
        self.span()
            .and_then(|span| now.to_zoned_datetime(TimeZone::UTC).checked_sub(span).ok())
            .map_or(floor, |zoned| zoned.timestamp().max(floor))
    }
}

/// 1000-01-01 00:00:00 UTC: MySQL's earliest `datetime`, well inside PostgreSQL's and jiff's.
fn earliest() -> Timestamp {
    laravel::time::civil::date(1000, 1, 1)
        .at(0, 0, 0, 0)
        .to_zoned_datetime(TimeZone::UTC)
        .map_or(Timestamp::MIN, |zoned| zoned.timestamp())
}

impl FromStr for Window {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || format!("expected a window such as `7 days`, got [{text}]");
        let words: Vec<&str> = text.split_whitespace().collect();
        // Blank is not set: the default window.
        if words.is_empty() {
            return Ok(Self {
                days: 7,
                ..Self::default()
            });
        }
        if !words.len().is_multiple_of(2) {
            return Err(invalid());
        }
        let mut window = Self::default();
        for pair in words.chunks(2) {
            let (Some(amount), Some(unit)) = (pair.first(), pair.get(1)) else {
                return Err(invalid());
            };
            let amount: i64 = amount.parse().map_err(|_| invalid())?;
            if !(0..=100_000).contains(&amount) {
                return Err(invalid());
            }
            let slot = match unit.to_ascii_lowercase().trim_end_matches('s') {
                "year" => &mut window.years,
                "month" => &mut window.months,
                "week" => &mut window.weeks,
                "day" => &mut window.days,
                "hour" => &mut window.hours,
                "minute" | "min" => &mut window.minutes,
                "second" | "sec" => &mut window.seconds,
                _ => return Err(invalid()),
            };
            *slot = slot.saturating_add(amount);
        }
        Ok(window)
    }
}

impl From<&str> for Window {
    /// A default written in code.
    ///
    /// # Panics
    ///
    /// Panics on an invalid default: a bug in the package.
    fn from(text: &str) -> Self {
        match text.parse() {
            Ok(window) => window,
            Err(error) => panic!("the default `{text}` is invalid: {error}"),
        }
    }
}

impl fmt::Display for Window {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        for (amount, unit) in [
            (self.years, "years"),
            (self.months, "months"),
            (self.weeks, "weeks"),
            (self.days, "days"),
            (self.hours, "hours"),
            (self.minutes, "minutes"),
            (self.seconds, "seconds"),
        ] {
            if amount != 0 {
                parts.push(format!("{amount} {unit}"));
            }
        }
        if parts.is_empty() {
            formatter.write_str("0 seconds")
        } else {
            formatter.write_str(&parts.join(" "))
        }
    }
}

/// SQL from static pieces and bound values. `db::raw!` takes one literal template, and the
/// ranking SQL has a `CASE` arm per configured weight, so it is put together from the same calls
/// that macro expands to (literal pieces, bound values), never from formatted text.
struct Sql(Raw);

impl Sql {
    fn new() -> Self {
        Self(Raw::__template())
    }

    fn push(&mut self, sql: &'static str) -> &mut Self {
        self.0.__sql(sql);
        self
    }

    fn bind<'a>(&mut self, value: impl Into<laravel::db::Value<'a>>) -> &mut Self {
        self.0.__value(value);
        self
    }

    fn case(&mut self, config: &LikesConfig) -> &mut Self {
        self.push("CASE type");
        for (reaction, weight) in &config.weights.0 {
            self.push(" WHEN ")
                .bind(reaction.as_str())
                .push(" THEN CAST(")
                .bind(*weight)
                .push(" AS DECIMAL(20,10))");
        }
        self.push(" ELSE CAST(")
            .bind(config.default_weight)
            .push(" AS DECIMAL(20,10)) END")
    }
}

/// `coalesce(<weighted sum>, 0)`: with no weights, the like count.
pub(crate) fn weighted_sum(config: &LikesConfig) -> Raw {
    let mut sql = Sql::new();
    sql.push("coalesce(");
    if config.weights.0.is_empty() {
        sql.push("COUNT(*)");
    } else {
        sql.push("SUM(").case(config).push(")");
    }
    sql.push(", 0)");
    sql.0
}

/// `coalesce(<trending>, 0)`: the host's raw SQL for `driver` (a PHP driver name) when it has
/// one, otherwise recent reactions boosted by the multiplier plus the all-time weighted score.
pub(crate) fn trending(config: &LikesConfig, driver: &str, now: Timestamp) -> Raw {
    let since = config.trending_window.since(now);
    if let Some(expression) = config.driver_expression(driver) {
        // Raw host SQL can't take bindings, so each `?` becomes the cut-off as a quoted literal:
        // a value we format ourselves, never request input.
        let literal = format!("'{}'", cutoff_literal(since, driver));
        let sql = expression.replace('?', &literal);
        return laravel::db::raw!(AssertSqlSafe(format!("coalesce({sql}, 0)")));
    }
    let mut sql = Sql::new();
    sql.push("coalesce(");
    if config.weights.0.is_empty() {
        sql.push("(SUM(CASE WHEN created_at >= ")
            .bind(since)
            .push(" THEN 1 ELSE 0 END) * CAST(")
            .bind(config.trending_recent_multiplier)
            .push(" AS DECIMAL(20,10)) + COUNT(*))");
    } else {
        sql.push("(SUM(CASE WHEN created_at >= ")
            .bind(since)
            .push(" THEN (")
            .case(config)
            .push(") ELSE 0 END) * CAST(")
            .bind(config.trending_recent_multiplier)
            .push(" AS DECIMAL(20,10)) + SUM(")
            .case(config)
            .push("))");
    }
    sql.push(", 0)");
    sql.0
}

/// The cut-off as the text the driver compares with a stored timestamp, to the second: Laravel
/// Rust writes SQLite timestamps as RFC 3339 UTC text (`2026-12-04T10:00:00.5+00:00`), and the
/// server databases read the `Y-m-d H:i:s` UTC text PHP's `toDateTimeString()` gives.
pub(crate) fn cutoff_literal(instant: Timestamp, driver: &str) -> String {
    let format = if driver == "sqlite" {
        "%Y-%m-%dT%H:%M:%S+00:00"
    } else {
        "%Y-%m-%d %H:%M:%S"
    };
    instant.to_zoned_datetime(TimeZone::UTC).strftime(format).to_string()
}

/// The PHP name of the default connection's driver (`sqlite`, `pgsql`, `mysql`, `mariadb`).
pub(crate) fn driver_name() -> laravel::Result<&'static str> {
    Ok(match laravel::db::default_connection()?.driver() {
        laravel::db::Driver::Sqlite => "sqlite",
        laravel::db::Driver::Postgres => "pgsql",
        laravel::db::Driver::MySql => "mysql",
        laravel::db::Driver::MariaDb => "mariadb",
    })
}
