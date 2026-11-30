//! `matomo-version`: the Matomo version, which also checks the URL and the
//! token in one cheap request.

use crate::api::{Api, ApiRequest, Params};
use crate::cli::commands::{Leaf, fixed};
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::Args;

pub(crate) static SPEC: CommandSpec = CommandSpec {
    summary: "Get the Matomo version; a cheap check of the URL and the token",
    method: Some("API.getMatomoVersion"),
    example: "matomo-cli matomo-version",
};

#[derive(Args, Debug)]
pub(crate) struct MatomoVersion {}

impl Leaf for MatomoVersion {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(api, &SPEC, &Params::new())
    }
}
