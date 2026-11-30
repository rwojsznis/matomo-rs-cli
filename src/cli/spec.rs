//! What the catalog and the help footer know about each command
//! (decision 10).

#[derive(Debug)]
pub struct CommandSpec {
    pub summary: &'static str,
    /// The API method it calls; `None` when its `METHOD` argument names the
    /// method (`report`, `call`).
    pub method: Option<&'static str>,
    pub example: &'static str,
}
