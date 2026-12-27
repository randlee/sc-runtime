#![cfg(test)]
use crate::{CronError, CronExpr, Timestamp};

#[test]
fn wrong_field_counts_return_invalid_cron() {
    for expression in ["*/5 * * * *", "0 0 0 1 1 * 2031 *", "@annually", "@DAILY"] {
        assert!(
            matches!(CronExpr::parse(expression), Err(error) if CronError::of(&error) == Some(CronError::InvalidCron { expression }))
        );
    }
}

// REQ-CRON-0102 and REQ-CRON-0113: grammar and aliases approved by pyr on 2026-12-10.
// A present outer option means accepted; the inner option is the first UTC occurrence.
#[test]
fn croner_5_grammar_and_next_occurrences() {
    let start = "2030-01-01T00:00:00Z".parse::<Timestamp>().unwrap();
    let cases = [
        (
            "seconds",
            "*/5 * * * * *",
            Some(Some("2030-01-01T00:00:05Z")),
        ),
        (
            "year",
            "0 0 0 1 1 * 2031",
            Some(Some("2031-01-01T00:00:00Z")),
        ),
        ("past year", "0 0 0 1 1 * 2020", Some(None)),
        (
            "hourly alias",
            "@hourly",
            Some(Some("2030-01-01T01:00:00Z")),
        ),
        ("daily alias", "@daily", Some(Some("2030-01-02T00:00:00Z"))),
        (
            "weekly alias",
            "@weekly",
            Some(Some("2030-01-06T00:00:00Z")),
        ),
        (
            "monthly alias",
            "@monthly",
            Some(Some("2030-02-01T00:00:00Z")),
        ),
        (
            "yearly alias",
            "@yearly",
            Some(Some("2031-01-01T00:00:00Z")),
        ),
        (
            "Sunday numbered 1",
            "0 0 0 * * 1",
            Some(Some("2030-01-06T00:00:00Z")),
        ),
        (
            "Saturday numbered 7",
            "0 0 0 * * 7",
            Some(Some("2030-01-05T00:00:00Z")),
        ),
        (
            "Sunday name",
            "0 0 0 * * SUN",
            Some(Some("2030-01-06T00:00:00Z")),
        ),
        ("full weekday name rejected", "0 0 0 * * Sunday", None),
        ("Sunday numbered 0 rejected", "0 0 0 * * 0", None),
        (
            "DOM and DOW intersection",
            "0 0 0 13 * FRI",
            Some(Some("2030-09-13T00:00:00Z")),
        ),
        (
            "day-of-month",
            "0 0 0 13 * *",
            Some(Some("2030-01-13T00:00:00Z")),
        ),
        (
            "month name",
            "0 0 0 1 JAN *",
            Some(Some("2031-01-01T00:00:00Z")),
        ),
        (
            "sloppy ranges",
            "0/15 * * * * *",
            Some(Some("2030-01-01T00:00:15Z")),
        ),
        ("five fields rejected", "*/5 * * * *", None),
        ("seconds out of range rejected", "60 * * * * *", None),
        (
            "last day",
            "0 0 0 L * *",
            Some(Some("2030-01-31T00:00:00Z")),
        ),
        (
            "nth weekday",
            "0 0 0 * * 2#1",
            Some(Some("2030-01-07T00:00:00Z")),
        ),
    ];
    for (name, expression, expected) in cases {
        let parsed = CronExpr::parse(expression);
        assert_eq!(parsed.is_ok(), expected.is_some(), "{name}: {expression}");
        if let Some(expected) = expected {
            let expected = expected.map(|t| t.parse::<Timestamp>().unwrap());
            assert_eq!(
                parsed.unwrap().next(start),
                expected,
                "{name}: {expression}"
            );
        }
    }
}
