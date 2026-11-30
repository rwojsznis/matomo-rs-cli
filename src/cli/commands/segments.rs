//! `segments`: the stored segments, and what a segment can filter on.

use crate::api::{Api, ApiRequest, Params};
use crate::cli::args::{SiteArgs, id_site};
use crate::cli::commands::{Leaf, fixed};
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::{Args, Subcommand};

#[derive(Subcommand, Debug)]
pub(crate) enum SegmentsCommand {
    /// The stored segments: name, definition (the value for --segment),
    /// and who sees them.
    List(List),
    /// What a segment can filter on: each name, its type (dimension or
    /// metric), category and accepted values.
    Metadata(Metadata),
    /// The most common values of one segment name, from recent visits.
    Values(Values),
}

impl SegmentsCommand {
    pub(crate) fn leaf(&self) -> &dyn Leaf {
        match self {
            SegmentsCommand::List(leaf) => leaf,
            SegmentsCommand::Metadata(leaf) => leaf,
            SegmentsCommand::Values(leaf) => leaf,
        }
    }
}

pub(crate) static LIST: CommandSpec = CommandSpec {
    summary: "List the stored segments and their definitions",
    method: Some("SegmentEditor.getAll"),
    example: "matomo-cli segments list --id-site 1",
};

pub(crate) static METADATA: CommandSpec = CommandSpec {
    summary: "List the segment names a site can filter on",
    method: Some("API.getSegmentsMetadata"),
    example: "matomo-cli segments metadata --id-site 1",
};

pub(crate) static VALUES: CommandSpec = CommandSpec {
    summary: "List the most common values of one segment name",
    method: Some("API.getSuggestedValuesForSegment"),
    example: "matomo-cli segments values browserCode --id-site 1",
};

#[derive(Args, Debug)]
pub(crate) struct List {
    /// Only the segments this site can use. Without it, the segments of
    /// every site. Sends `idSite`.
    #[arg(long, env = "MATOMO_ID_SITE", value_parser = id_site, value_name = "ID")]
    id_site: Option<String>,
}

impl Leaf for List {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &LIST,
            &Params::new().opt("idSite", self.id_site.as_ref()),
        )
    }
}

#[derive(Args, Debug)]
pub(crate) struct Metadata {
    #[command(flatten)]
    site: SiteArgs,
}

impl Leaf for Metadata {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &METADATA,
            &Params::new().add("idSites", &self.site.id_site),
        )
    }
}

#[derive(Args, Debug)]
pub(crate) struct Values {
    /// The segment name: `segment` in `matomo-cli segments metadata`, like
    /// browserCode or pageUrl. Sends `segmentName`.
    #[arg(value_name = "SEGMENT_NAME")]
    segment_name: String,

    #[command(flatten)]
    site: SiteArgs,
}

impl Leaf for Values {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &VALUES,
            &Params::new()
                .add("segmentName", &self.segment_name)
                .add("idSite", &self.site.id_site),
        )
    }
}
