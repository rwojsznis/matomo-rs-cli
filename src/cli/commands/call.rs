//! `call`: any read method with any parameters, for what the other commands
//! do not cover. The read rule and the parameter checks still apply
//! (decision 1).

use crate::api::{Api, ApiRequest, Params, ReadMethod};
use crate::cli::args::ParamArgs;
use crate::cli::commands::Leaf;
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::Args;

pub(crate) static SPEC: CommandSpec = CommandSpec {
    summary: "Call any read method with your own parameters",
    method: None,
    example: "matomo-cli call API.getProcessedReport -p idSite=1 -p period=day -p date=yesterday -p apiModule=VisitsSummary -p apiAction=get",
};

#[derive(Args, Debug)]
pub(crate) struct Call {
    /// The method, Module.action: any whose action starts with get, is,
    /// has, can or does (decision 1). Matomo's reference lists them:
    /// <https://developer.matomo.org/api-reference/reporting-api>
    #[arg(value_name = "METHOD")]
    method: String,

    #[command(flatten)]
    params: ParamArgs,
}

impl Leaf for Call {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        let method = ReadMethod::parse(&self.method)?;
        api.request(&method, &Params::new().extra(&self.params.param))
    }
}
