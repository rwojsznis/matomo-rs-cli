//! The flags several commands share, and their value parsers (decision 8).

use clap::{Args, ValueEnum};

/// `--id-site`, for every command about one site or several.
#[derive(Args, Debug)]
pub(crate) struct SiteArgs {
    /// The site: its ID (`idsite` in `matomo-cli sites list`), a
    /// comma-separated list of IDs, or `all`. Several sites give one result
    /// per site, keyed by ID. Sends `idSite` (`idSites` where the method takes
    /// a list).
    #[arg(long, env = "MATOMO_ID_SITE", value_parser = id_site, value_name = "ID")]
    pub(crate) id_site: String,
}

/// `--period` and `--date`, for the commands that need both.
#[derive(Args, Debug)]
pub(crate) struct PeriodArgs {
    /// The length of each period. range: one period over the whole --date
    /// range. Sends `period`.
    #[arg(long, value_enum)]
    pub(crate) period: Period,

    /// The date, in the site's time zone: YYYY-MM-DD, today, yesterday,
    /// lastN, previousN, or a range YYYY-MM-DD,YYYY-MM-DD. With a range and a
    /// period other than range, the result has one entry per period, keyed
    /// by date. Matomo checks the value. Sends `date`.
    #[arg(long, allow_hyphen_values = true)]
    pub(crate) date: String,
}

/// `--param`, for the parameters no flag covers.
#[derive(Args, Debug)]
pub(crate) struct ParamArgs {
    /// Any other API parameter, sent as given: --param idGoal=1. Repeat it
    /// for more. Only a name that ends in [] may repeat:
    /// --param compareDates[]=2026-10-01.
    #[arg(long, short = 'p', value_name = "NAME=VALUE", value_parser = key_value)]
    pub(crate) param: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Period {
    Day,
    Week,
    Month,
    Year,
    Range,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum SortOrder {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum FormatMetrics {
    /// Raw numbers: 0.45 for a rate, 125 for a duration in seconds.
    #[value(name = "0")]
    Raw,
    /// Display strings: "45%", "00:02:05".
    #[value(name = "1")]
    Formatted,
    /// Matomo's default: raw, except that rates are strings like "45%".
    #[value(name = "bc")]
    Bc,
}

/// The exact API spelling of an enum value: its clap name (decision 8).
pub(crate) fn api_name(value: &impl ValueEnum) -> String {
    value
        .to_possible_value()
        .map_or_default(|v| v.get_name().to_owned())
}

/// A site ID, a comma-separated list of them, or `all`.
pub(crate) fn id_site(value: &str) -> Result<String, String> {
    let is_id = |id: &str| {
        !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
            && id.parse::<u32>().is_ok_and(|n| n > 0)
    };
    if value == "all" || value.split(',').all(is_id) {
        Ok(value.to_owned())
    } else {
        Err("expected a site ID like 4, a list like 2,4, or all".to_owned())
    }
}

/// `NAME=VALUE`, split at the first `=`. `Api::request` checks the name.
pub(crate) fn key_value(value: &str) -> Result<(String, String), String> {
    value
        .split_once('=')
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .ok_or_else(|| "expected NAME=VALUE".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_are_sent_in_the_api_spelling() {
        let periods: Vec<String> = Period::value_variants().iter().map(api_name).collect();
        assert_eq!(periods, ["day", "week", "month", "year", "range"]);
        assert_eq!(api_name(&SortOrder::Desc), "desc");
        let metrics: Vec<String> = FormatMetrics::value_variants()
            .iter()
            .map(api_name)
            .collect();
        assert_eq!(metrics, ["0", "1", "bc"]);
    }

    #[test]
    fn a_site_is_an_id_a_list_or_all() {
        for good in ["4", "2,4", "all", "10,20,30"] {
            assert_eq!(id_site(good).unwrap(), good);
        }
        for bad in [
            "",
            "0",
            "-1",
            "+4",
            "4,",
            ",4",
            "a",
            "ALL",
            "2, 4",
            "99999999999",
        ] {
            assert!(id_site(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_param_splits_at_the_first_equals_sign() {
        assert_eq!(
            key_value("segment=browserCode==FF").unwrap(),
            ("segment".to_owned(), "browserCode==FF".to_owned())
        );
        assert_eq!(
            key_value("label=").unwrap(),
            ("label".to_owned(), String::new())
        );
        assert!(key_value("idGoal").is_err());
    }
}
