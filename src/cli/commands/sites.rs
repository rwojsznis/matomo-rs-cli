//! `sites`: the sites (websites, apps) the token can view.

use crate::api::{Api, ApiRequest, Params};
use crate::cli::commands::{Leaf, fixed};
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::{Args, Subcommand};

#[derive(Subcommand, Debug)]
pub(crate) enum SitesCommand {
    /// Every site the token can view: ID, name, URL, time zone, currency.
    /// The IDs are the values for --id-site.
    List(List),
    /// One site.
    Get(Get),
    /// The URLs of one site: the main URL and its aliases.
    Urls(Urls),
    /// The sites whose name or URL contains a text.
    Search(Search),
}

impl SitesCommand {
    pub(crate) fn leaf(&self) -> &dyn Leaf {
        match self {
            SitesCommand::List(leaf) => leaf,
            SitesCommand::Get(leaf) => leaf,
            SitesCommand::Urls(leaf) => leaf,
            SitesCommand::Search(leaf) => leaf,
        }
    }
}

pub(crate) static LIST: CommandSpec = CommandSpec {
    summary: "List the sites the token can view",
    method: Some("SitesManager.getSitesWithAtLeastViewAccess"),
    example: "matomo-cli sites list",
};

pub(crate) static GET: CommandSpec = CommandSpec {
    summary: "Get one site",
    method: Some("SitesManager.getSiteFromId"),
    example: "matomo-cli sites get 1",
};

pub(crate) static URLS: CommandSpec = CommandSpec {
    summary: "List the URLs of one site: the main URL and its aliases",
    method: Some("SitesManager.getSiteUrlsFromId"),
    example: "matomo-cli sites urls 1",
};

pub(crate) static SEARCH: CommandSpec = CommandSpec {
    summary: "Find the sites whose name or URL contains a text",
    method: Some("SitesManager.getPatternMatchSites"),
    example: "matomo-cli sites search example --limit 5",
};

/// A positional site ID.
#[derive(Args, Debug)]
pub(crate) struct IdSite {
    /// The site ID: `idsite` in `matomo-cli sites list`. Sends `idSite`.
    #[arg(value_name = "ID_SITE", value_parser = clap::value_parser!(u32).range(1..))]
    id_site: u32,
}

#[derive(Args, Debug)]
pub(crate) struct List {
    /// The most sites to list. Sends `limit`.
    #[arg(long, value_name = "N")]
    limit: Option<u32>,
}

impl Leaf for List {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(api, &LIST, &Params::new().opt("limit", self.limit))
    }
}

#[derive(Args, Debug)]
pub(crate) struct Get {
    #[command(flatten)]
    site: IdSite,
}

impl Leaf for Get {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(api, &GET, &Params::new().add("idSite", &self.site.id_site))
    }
}

#[derive(Args, Debug)]
pub(crate) struct Urls {
    #[command(flatten)]
    site: IdSite,
}

impl Leaf for Urls {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(api, &URLS, &Params::new().add("idSite", &self.site.id_site))
    }
}

#[derive(Args, Debug)]
pub(crate) struct Search {
    /// The text to look for in the site names and URLs. Sends `pattern`.
    #[arg(value_name = "PATTERN")]
    pattern: String,

    /// The most sites to list. Sends `limit`.
    #[arg(long, value_name = "N")]
    limit: Option<u32>,
}

impl Leaf for Search {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &SEARCH,
            &Params::new()
                .add("pattern", &self.pattern)
                .opt("limit", self.limit),
        )
    }
}
