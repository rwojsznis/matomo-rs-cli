//! `reports list`: the catalog of reports, for `report` to fetch.

use crate::api::{Api, ApiRequest, Params};
use crate::cli::args::{Period, SiteArgs, api_name};
use crate::cli::commands::{Leaf, fixed};
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::{Args, Subcommand};

#[derive(Subcommand, Debug)]
pub(crate) enum ReportsCommand {
    /// Every report of a site: its module and action (the METHOD for
    /// `matomo-cli report` is module.action), name, category, parameters,
    /// dimension and metrics.
    List(List),
}

impl ReportsCommand {
    pub(crate) fn leaf(&self) -> &dyn Leaf {
        match self {
            ReportsCommand::List(leaf) => leaf,
        }
    }
}

pub(crate) static LIST: CommandSpec = CommandSpec {
    summary: "List the reports of a site, with their methods and metrics",
    method: Some("API.getReportMetadata"),
    example: "matomo-cli reports list --id-site 1 --hide-metrics-doc",
};

#[derive(Args, Debug)]
pub(crate) struct List {
    #[command(flatten)]
    site: SiteArgs,

    /// Describe the reports for this period, with --date. Sends `period`.
    #[arg(long, value_enum, requires = "date")]
    period: Option<Period>,

    /// Describe the reports for this date, with --period. Sends `date`.
    #[arg(long, requires = "period", allow_hyphen_values = true)]
    date: Option<String>,

    /// Leave out each metric's documentation, which is most of the output.
    /// Sends `hideMetricsDoc=1`.
    #[arg(long)]
    hide_metrics_doc: bool,

    /// Also list the subtable reports, which `report --id-subtable` reads.
    /// Sends `showSubtableReports=1`.
    #[arg(long)]
    show_subtable_reports: bool,
}

impl Leaf for List {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &LIST,
            &Params::new()
                .add("idSites", &self.site.id_site)
                .opt("period", self.period.as_ref().map(api_name))
                .opt("date", self.date.as_ref())
                .flag("hideMetricsDoc", self.hide_metrics_doc)
                .flag("showSubtableReports", self.show_subtable_reports),
        )
    }
}
