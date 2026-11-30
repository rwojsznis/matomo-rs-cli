//! `annotations`: the notes people put on the evolution graph (a launch, an
//! outage), which often explain a jump in a report.

use crate::api::{Api, ApiRequest, Params};
use crate::cli::args::{Period, SiteArgs, api_name};
use crate::cli::commands::{Leaf, fixed};
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::{Args, Subcommand};

#[derive(Subcommand, Debug)]
pub(crate) enum AnnotationsCommand {
    /// The annotations of a site: date, note, author, starred.
    List(List),
}

impl AnnotationsCommand {
    pub(crate) fn leaf(&self) -> &dyn Leaf {
        match self {
            AnnotationsCommand::List(leaf) => leaf,
        }
    }
}

pub(crate) static LIST: CommandSpec = CommandSpec {
    summary: "List the annotations of a site",
    method: Some("Annotations.getAll"),
    example: "matomo-cli annotations list --id-site 1 --period month --date today --last-n 12",
};

#[derive(Args, Debug)]
pub(crate) struct List {
    #[command(flatten)]
    site: SiteArgs,

    /// The date, or the last day of --last-n periods: YYYY-MM-DD, today,
    /// a range YYYY-MM-DD,YYYY-MM-DD... Without it, every annotation. Sends
    /// date.
    #[arg(long, allow_hyphen_values = true)]
    date: Option<String>,

    /// The period of --date. Matomo's default is day. Sends `period`.
    #[arg(long, value_enum)]
    period: Option<Period>,

    /// The number of periods up to --date. Sends `lastN`.
    #[arg(long, value_name = "N")]
    last_n: Option<u32>,
}

impl Leaf for List {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &LIST,
            &Params::new()
                .add("idSite", &self.site.id_site)
                .opt("date", self.date.as_ref())
                .opt("period", self.period.as_ref().map(api_name))
                .opt("lastN", self.last_n),
        )
    }
}
