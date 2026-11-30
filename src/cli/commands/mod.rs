//! One module per command group. Each leaf has a clap args struct, a
//! `static` spec, and a `Leaf` impl with a pure `request()` (decision 10).

pub(crate) mod annotations;
pub(crate) mod call;
pub(crate) mod goals;
pub(crate) mod live;
pub(crate) mod report;
pub(crate) mod reports;
pub(crate) mod segments;
pub(crate) mod sites;
pub(crate) mod version;

use crate::api::{Api, ApiRequest, Params, ReadMethod};
use crate::cli::spec::CommandSpec;
use crate::error::Error;

pub(crate) trait Leaf {
    /// The one request, built and checked without the network. The
    /// dispatcher prints it (`--dry-run`) or sends it.
    fn request(&self, api: &Api) -> Result<ApiRequest, Error>;
}

/// The request of a command whose spec names its method.
pub(crate) fn fixed(api: &Api, spec: &CommandSpec, params: &Params) -> Result<ApiRequest, Error> {
    api.request(&ReadMethod::parse(spec.method.unwrap_or_default())?, params)
}
