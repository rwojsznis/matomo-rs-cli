//! `report`: any report, with the standard report parameters as flags.

use crate::api::{Api, ApiRequest, Params, ReadMethod};
use crate::cli::args::{FormatMetrics, ParamArgs, PeriodArgs, SiteArgs, SortOrder, api_name};
use crate::cli::commands::Leaf;
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::Args;

pub(crate) static SPEC: CommandSpec = CommandSpec {
    summary: "Fetch one report: any read method, with idSite, period, date and the report filters",
    method: None,
    example: "matomo-cli report Actions.getPageUrls --id-site 1 --period month --date today --flat --filter-limit 10",
};

#[derive(Args, Debug)]
pub(crate) struct Report {
    /// The report's method, Module.action, as `matomo-cli reports list`
    /// gives them: VisitsSummary.get, Actions.getPageUrls,
    /// Referrers.getReferrerType. It must read (decision 1).
    #[arg(value_name = "METHOD")]
    method: String,

    #[command(flatten)]
    site: SiteArgs,

    #[command(flatten)]
    period: PeriodArgs,

    /// Only the visits that match: a definition like
    /// browserCode==FF;countryCode==de. Many Matomos (Matomo Cloud) report
    /// only on stored segments: take a `definition` from `matomo-cli
    /// segments list`. Sends `segment`.
    #[arg(long)]
    segment: Option<String>,

    /// The rows of one subtable: the `idsubdatatable` of a row in the
    /// parent report. Sends `idSubtable`.
    #[arg(long, value_name = "ID")]
    id_subtable: Option<u64>,

    /// Put each row's subtable rows under it, in `subtable`. Sends
    /// expanded=1.
    #[arg(long)]
    expanded: bool,

    /// One flat list of rows instead of a tree: page URLs with their
    /// folders, for example. Sends `flat=1`.
    #[arg(long)]
    flat: bool,

    /// The most rows to return; -1 for all. Matomo's default is 100. Sends
    /// `filter_limit`.
    #[arg(long, value_name = "N", allow_negative_numbers = true,
          value_parser = clap::value_parser!(i64).range(-1..))]
    filter_limit: Option<i64>,

    /// The rows to skip first. Sends `filter_offset`.
    #[arg(long, value_name = "N")]
    filter_offset: Option<u64>,

    /// The column to sort by: `nb_visits`, `nb_hits`, label... Sends
    /// `filter_sort_column`.
    #[arg(long, value_name = "COLUMN")]
    filter_sort_column: Option<String>,

    /// The sort order. Sends `filter_sort_order`.
    #[arg(long, value_enum)]
    filter_sort_order: Option<SortOrder>,

    /// Only the rows whose --filter-column (default: label) matches this
    /// regular expression. Sends `filter_pattern`.
    #[arg(long, value_name = "REGEX")]
    filter_pattern: Option<String>,

    /// The column --filter-pattern looks at. Sends `filter_column`.
    #[arg(long, value_name = "COLUMN")]
    filter_column: Option<String>,

    /// Only the row with this label; for a tree, join the levels with `>`:
    /// "blog > 2026". Sends `label`.
    #[arg(long)]
    label: Option<String>,

    /// Only these columns, comma-separated: `nb_visits,nb_actions`. Sends
    /// showColumns.
    #[arg(long, value_name = "COLUMNS")]
    show_columns: Option<String>,

    /// Leave out these columns, comma-separated. Sends `hideColumns`.
    #[arg(long, value_name = "COLUMNS")]
    hide_columns: Option<String>,

    /// How to write the metrics. Sends `format_metrics`.
    #[arg(long, value_enum)]
    format_metrics: Option<FormatMetrics>,

    #[command(flatten)]
    params: ParamArgs,
}

impl Leaf for Report {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        let method = ReadMethod::parse(&self.method)?;
        let params = Params::new()
            .add("idSite", &self.site.id_site)
            .add("period", &api_name(&self.period.period))
            .add("date", &self.period.date)
            .opt("segment", self.segment.as_ref())
            .opt("idSubtable", self.id_subtable)
            .flag("expanded", self.expanded)
            .flag("flat", self.flat)
            .opt("filter_limit", self.filter_limit)
            .opt("filter_offset", self.filter_offset)
            .opt("filter_sort_column", self.filter_sort_column.as_ref())
            .opt(
                "filter_sort_order",
                self.filter_sort_order.as_ref().map(api_name),
            )
            .opt("filter_pattern", self.filter_pattern.as_ref())
            .opt("filter_column", self.filter_column.as_ref())
            .opt("label", self.label.as_ref())
            .opt("showColumns", self.show_columns.as_ref())
            .opt("hideColumns", self.hide_columns.as_ref())
            .opt("format_metrics", self.format_metrics.as_ref().map(api_name))
            .extra(&self.params.param);
        api.request(&method, &params)
    }
}
