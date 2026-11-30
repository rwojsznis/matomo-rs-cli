//! `goals`: the goals of a site. Their conversions are reports:
//! `report Goals.get --param idGoal=N`.

use crate::api::{Api, ApiRequest, Params};
use crate::cli::args::SiteArgs;
use crate::cli::commands::{Leaf, fixed};
use crate::cli::spec::CommandSpec;
use crate::error::Error;
use clap::{Args, Subcommand};

#[derive(Subcommand, Debug)]
pub(crate) enum GoalsCommand {
    /// The goals of a site: ID, name, what triggers them, revenue.
    List(List),
    /// One goal.
    Get(Get),
}

impl GoalsCommand {
    pub(crate) fn leaf(&self) -> &dyn Leaf {
        match self {
            GoalsCommand::List(leaf) => leaf,
            GoalsCommand::Get(leaf) => leaf,
        }
    }
}

pub(crate) static LIST: CommandSpec = CommandSpec {
    summary: "List the goals of a site",
    method: Some("Goals.getGoals"),
    example: "matomo-cli goals list --id-site 1",
};

pub(crate) static GET: CommandSpec = CommandSpec {
    summary: "Get one goal",
    method: Some("Goals.getGoal"),
    example: "matomo-cli goals get 2 --id-site 1",
};

#[derive(Args, Debug)]
pub(crate) struct List {
    #[command(flatten)]
    site: SiteArgs,

    /// Sort the goals by name, not by ID. Sends `orderByName=1`.
    #[arg(long)]
    order_by_name: bool,
}

impl Leaf for List {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &LIST,
            &Params::new()
                .add("idSite", &self.site.id_site)
                .flag("orderByName", self.order_by_name),
        )
    }
}

#[derive(Args, Debug)]
pub(crate) struct Get {
    /// The goal ID: `idgoal` in `matomo-cli goals list`. Sends `idGoal`.
    #[arg(value_name = "ID_GOAL", value_parser = clap::value_parser!(u32).range(1..))]
    id_goal: u32,

    #[command(flatten)]
    site: SiteArgs,
}

impl Leaf for Get {
    fn request(&self, api: &Api) -> Result<ApiRequest, Error> {
        fixed(
            api,
            &GET,
            &Params::new()
                .add("idSite", &self.site.id_site)
                .add("idGoal", &self.id_goal),
        )
    }
}
