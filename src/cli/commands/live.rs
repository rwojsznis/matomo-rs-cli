//! `live`: single visits, the real-time counters, and visitor profiles.

use crate::api::{Api, ApiRequest, Params};
use crate::cli::args::{Period, SiteArgs, api_name};
use crate::cli::commands::{Leaf, fixed};
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::{Args, Subcommand};

#[derive(Subcommand, Debug)]
pub(crate) enum LiveCommand {
    /// The last visits, newest first, each with its actions: pages,
    /// events, goals, referrer, device and location.
    Visits(Visits),
    /// Visits, actions, visitors and conversions in the last N minutes.
    Counters(Counters),
    /// One visitor's profile: every visit, first and last, totals.
    Profile(Profile),
}

impl LiveCommand {
    pub(crate) fn leaf(&self) -> &dyn Leaf {
        match self {
            LiveCommand::Visits(leaf) => leaf,
            LiveCommand::Counters(leaf) => leaf,
            LiveCommand::Profile(leaf) => leaf,
        }
    }
}

pub(crate) static VISITS: CommandSpec = CommandSpec {
    summary: "List the last visits, each with its actions",
    method: Some("Live.getLastVisitsDetails"),
    example: "matomo-cli live visits --id-site 1 --filter-limit 10 --do-not-fetch-actions",
};

pub(crate) static COUNTERS: CommandSpec = CommandSpec {
    summary: "Count the visits, actions, visitors and conversions of the last N minutes",
    method: Some("Live.getCounters"),
    example: "matomo-cli live counters --id-site 1 --last-minutes 30",
};

pub(crate) static PROFILE: CommandSpec = CommandSpec {
    summary: "Get one visitor's profile: visits, totals, devices, locations",
    method: Some("Live.getVisitorProfile"),
    example: "matomo-cli live profile --id-site 1 --visitor-id 4e4f3f5a6b7c8d9e",
};

#[derive(Args, Debug)]
pub(crate) struct Visits {
    #[command(flatten)]
    site: SiteArgs,

    /// Only the visits in this period, with --date. Sends `period`.
    #[arg(long, value_enum, requires = "date")]
    period: Option<Period>,

    /// Only the visits on this date or range, with --period. Sends `date`.
    #[arg(long, requires = "period", allow_hyphen_values = true)]
    date: Option<String>,

    /// Only the visits that match: visitorType==returning. Any definition
    /// works here, stored or not. Sends `segment`.
    #[arg(long)]
    segment: Option<String>,

    /// Only the visits since this Unix time. Sends `minTimestamp`.
    #[arg(long, value_name = "SECONDS")]
    min_timestamp: Option<u64>,

    /// Flatten each visit's actions into numbered columns. Sends `flat=1`.
    #[arg(long)]
    flat: bool,

    /// Leave out each visit's actions: much less output. Sends
    /// doNotFetchActions=1.
    #[arg(long)]
    do_not_fetch_actions: bool,

    /// The most visits to return; -1 for all. Sends `filter_limit`.
    #[arg(long, value_name = "N", allow_negative_numbers = true,
          value_parser = clap::value_parser!(i64).range(-1..))]
    filter_limit: Option<i64>,

    /// The visits to skip first. Sends `filter_offset`.
    #[arg(long, value_name = "N")]
    filter_offset: Option<u64>,
}

impl Leaf for Visits {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &VISITS,
            &Params::new()
                .add("idSite", &self.site.id_site)
                .opt("period", self.period.as_ref().map(api_name))
                .opt("date", self.date.as_ref())
                .opt("segment", self.segment.as_ref())
                .opt("minTimestamp", self.min_timestamp)
                .flag("flat", self.flat)
                .flag("doNotFetchActions", self.do_not_fetch_actions)
                .opt("filter_limit", self.filter_limit)
                .opt("filter_offset", self.filter_offset),
        )
    }
}

#[derive(Args, Debug)]
pub(crate) struct Counters {
    #[command(flatten)]
    site: SiteArgs,

    /// The window, in minutes, up to now. Sends `lastMinutes`.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    last_minutes: u32,

    /// Only the visits that match. Sends `segment`.
    #[arg(long)]
    segment: Option<String>,
}

impl Leaf for Counters {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &COUNTERS,
            &Params::new()
                .add("idSite", &self.site.id_site)
                .add("lastMinutes", &self.last_minutes)
                .opt("segment", self.segment.as_ref()),
        )
    }
}

#[derive(Args, Debug)]
pub(crate) struct Profile {
    #[command(flatten)]
    site: SiteArgs,

    /// The visitor: `visitorId` in `matomo-cli live visits`. Without it,
    /// the most recent visitor. Sends `visitorId`.
    #[arg(long, value_name = "ID")]
    visitor_id: Option<String>,

    /// Pick the most recent visitor among the visits that match. Sends
    /// segment.
    #[arg(long)]
    segment: Option<String>,

    /// The most visits to include. Sends `limitVisits`.
    #[arg(long, value_name = "N")]
    limit_visits: Option<u32>,
}

impl Leaf for Profile {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &PROFILE,
            &Params::new()
                .add("idSite", &self.site.id_site)
                .opt("visitorId", self.visitor_id.as_ref())
                .opt("segment", self.segment.as_ref())
                .opt("limitVisits", self.limit_visits),
        )
    }
}
