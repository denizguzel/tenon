//! What a request costs, and a monthly tally the UI keeps to warn before a soft limit.
//!
//! Only the Claude API with the user's key has known prices here. Requests through a CLI
//! (subscriptions), local servers and other OpenAI-compatible services report no cost.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tenon_model::AiProvider;

use crate::provider::Usage;

/// When [`PRICES`] was last checked against the provider's price list.
pub const PRICES_CHECKED: &str = "2026-12-15";

/// A model's prices in USD per million tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelPrice {
    pub model: &'static str,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    /// Writing the 5-minute cache.
    pub cache_write: f64,
    /// Higher prices for prompts above a size, where the model has them.
    pub long_prompt: Option<LongPromptPrice>,
}

/// Prices for prompts with more than `above_tokens` input tokens (cached ones included).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LongPromptPrice {
    pub above_tokens: u64,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

/// The Claude API's prices (platform.claude.com pricing page, checked on
/// [`PRICES_CHECKED`]).
pub const PRICES: &[ModelPrice] = &[
    ModelPrice {
        model: "claude-opus-5-5",
        input: 4.0,
        output: 20.0,
        cache_read: 0.20,
        cache_write: 5.0,
        long_prompt: None,
    },
    ModelPrice {
        model: "claude-sonnet-5-5",
        input: 2.0,
        output: 10.0,
        cache_read: 0.10,
        cache_write: 2.50,
        long_prompt: None,
    },
    ModelPrice {
        model: "claude-haiku-5-5",
        input: 0.10,
        output: 0.50,
        cache_read: 0.01,
        cache_write: 0.125,
        // Above 100k prompt tokens input and output cost 5x; the cache prices are assumed
        // to scale the same way.
        long_prompt: Some(LongPromptPrice {
            above_tokens: 100_000,
            input: 0.50,
            output: 2.50,
            cache_read: 0.05,
            cache_write: 0.625,
        }),
    },
];

/// The price of `model`, if known.
pub fn price(model: &str) -> Option<&'static ModelPrice> {
    PRICES.iter().find(|price| price.model == model)
}

/// The estimated cost of one request in USD, or `None` when it has no known price (CLI
/// subscriptions, local servers, unknown models).
pub fn estimate_cost(provider: AiProvider, model: &str, usage: &Usage) -> Option<f64> {
    if provider != AiProvider::Anthropic {
        return None;
    }
    let price = price(model)?;
    let (input, output, cache_read, cache_write) = match price.long_prompt {
        Some(long) if usage.total_input() > long.above_tokens => {
            (long.input, long.output, long.cache_read, long.cache_write)
        }
        _ => (
            price.input,
            price.output,
            price.cache_read,
            price.cache_write,
        ),
    };
    let millions = |tokens: u64| tokens as f64 / 1_000_000.0;
    Some(
        millions(usage.input_tokens) * input
            + millions(usage.output_tokens) * output
            + millions(usage.cache_read_tokens) * cache_read
            + millions(usage.cache_write_tokens) * cache_write,
    )
}

/// A calendar month (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct YearMonth {
    pub year: i32,
    /// 1 to 12.
    pub month: u8,
}

impl YearMonth {
    /// The month a Unix time falls in (UTC).
    pub fn from_unix_secs(secs: i64) -> Self {
        // Howard Hinnant's days-to-civil algorithm.
        let days = secs.div_euclid(86_400);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self {
            year: i32::try_from(year).unwrap_or(i32::MAX),
            month: u8::try_from(month).unwrap_or(1),
        }
    }

    /// The current month (UTC).
    pub fn now() -> Self {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        Self::from_unix_secs(secs)
    }

    /// `2026-12`, the ledger's key.
    pub fn key(self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }
}

/// One month's requests.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MonthUsage {
    #[serde(default)]
    pub requests: u32,
    /// Requests without a known price (they add nothing to `cost_usd`).
    #[serde(default)]
    pub unpriced_requests: u32,
    #[serde(default)]
    pub cost_usd: f64,
    #[serde(default)]
    pub usage: Usage,
}

/// Usage per month, for the UI to persist with its settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageLedger {
    /// By [`YearMonth::key`].
    #[serde(default)]
    pub months: BTreeMap<String, MonthUsage>,
}

/// Where a month stands against the soft limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LimitStatus {
    /// No limit, or below 80% of it.
    Under,
    /// At 80% of the limit or more.
    Near { spent_usd: f64, limit_usd: f64 },
    /// At or over the limit.
    Reached { spent_usd: f64, limit_usd: f64 },
}

impl UsageLedger {
    /// Adds a request; `cost_usd` from [`estimate_cost`].
    pub fn record(&mut self, month: YearMonth, usage: &Usage, cost_usd: Option<f64>) {
        let entry = self.months.entry(month.key()).or_default();
        entry.requests += 1;
        entry.usage.add(usage);
        match cost_usd {
            Some(cost) => entry.cost_usd += cost,
            None => entry.unpriced_requests += 1,
        }
    }

    pub fn month(&self, month: YearMonth) -> MonthUsage {
        self.months.get(&month.key()).cloned().unwrap_or_default()
    }

    /// The month's spending against `limit_usd` (`None` or a limit of 0 means no limit).
    pub fn check_limit(&self, month: YearMonth, limit_usd: Option<f64>) -> LimitStatus {
        let Some(limit_usd) = limit_usd.filter(|limit| *limit > 0.0) else {
            return LimitStatus::Under;
        };
        let spent_usd = self.month(month).cost_usd;
        if spent_usd >= limit_usd {
            LimitStatus::Reached {
                spent_usd,
                limit_usd,
            }
        } else if spent_usd >= limit_usd * 0.8 {
            LimitStatus::Near {
                spent_usd,
                limit_usd,
            }
        } else {
            LimitStatus::Under
        }
    }

    /// Forgets all but the newest `months` months.
    pub fn keep_recent(&mut self, months: usize) {
        while self.months.len() > months {
            let Some(oldest) = self.months.keys().next().cloned() else {
                return;
            };
            self.months.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input: u64, output: u64, read: u64, write: u64) -> Usage {
        Usage {
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: read,
            cache_write_tokens: write,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn costs() {
        let haiku = estimate_cost(
            AiProvider::Anthropic,
            "claude-haiku-5-5",
            &usage(10_000, 10_000, 10_000, 10_000),
        )
        .unwrap();
        assert!(close(haiku, 0.01 * (0.10 + 0.50 + 0.01 + 0.125)));
        let long = estimate_cost(
            AiProvider::Anthropic,
            "claude-haiku-5-5",
            &usage(150_000, 0, 0, 0),
        )
        .unwrap();
        assert!(close(long, 0.15 * 0.50));
        assert!(close(
            estimate_cost(
                AiProvider::Anthropic,
                "claude-opus-5-5",
                &usage(6000, 500, 0, 0)
            )
            .unwrap(),
            0.006 * 4.0 + 0.0005 * 20.0
        ));
        let none = usage(1, 1, 0, 0);
        assert_eq!(
            estimate_cost(AiProvider::Anthropic, "claude-unknown", &none),
            None
        );
        assert_eq!(
            estimate_cost(AiProvider::ClaudeCode, "claude-haiku-5-5", &none),
            None
        );
        assert_eq!(
            estimate_cost(AiProvider::OpenAiCompatible, "claude-haiku-5-5", &none),
            None
        );
    }

    #[test]
    fn months() {
        assert_eq!(
            YearMonth::from_unix_secs(0),
            YearMonth {
                year: 1970,
                month: 1
            }
        );
        // 2026-12-15T12:00:00Z
        assert_eq!(YearMonth::from_unix_secs(1_797_336_000).key(), "2026-12");
        // 2024-02-29T23:59:59Z
        assert_eq!(YearMonth::from_unix_secs(1_709_251_199).key(), "2024-02");
        assert_eq!(YearMonth::from_unix_secs(1_709_251_200).key(), "2024-03");
    }

    #[test]
    fn ledger_and_soft_limit() {
        let mut ledger = UsageLedger::default();
        let dec = YearMonth {
            year: 2026,
            month: 12,
        };
        ledger.record(dec, &usage(10, 5, 0, 0), Some(0.5));
        ledger.record(dec, &usage(10, 5, 0, 0), None);
        let month = ledger.month(dec);
        assert_eq!(month.requests, 2);
        assert_eq!(month.unpriced_requests, 1);
        assert_eq!(month.usage.input_tokens, 20);
        assert_eq!(ledger.check_limit(dec, None), LimitStatus::Under);
        assert_eq!(ledger.check_limit(dec, Some(1.0)), LimitStatus::Under);
        assert!(matches!(
            ledger.check_limit(dec, Some(0.6)),
            LimitStatus::Near { .. }
        ));
        assert!(matches!(
            ledger.check_limit(dec, Some(0.5)),
            LimitStatus::Reached { .. }
        ));

        let json = serde_json::to_string(&ledger).unwrap();
        let back: UsageLedger = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ledger);
        assert_eq!(
            serde_json::from_str::<UsageLedger>("{}").unwrap(),
            UsageLedger::default()
        );

        ledger.record(
            YearMonth {
                year: 2027,
                month: 1,
            },
            &Usage::default(),
            None,
        );
        ledger.keep_recent(1);
        assert_eq!(ledger.months.keys().collect::<Vec<_>>(), ["2027-01"]);
    }
}
