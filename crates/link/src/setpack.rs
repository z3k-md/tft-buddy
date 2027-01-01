//! The set pack as the catalog server sends it.

use std::time::Duration;

use buddy_set::SetPack;

use crate::cache::Payload;

impl Payload for SetPack {
    const ROUTE: &str = "/api/setpack";
    const SCHEMA: u32 = SetPack::SCHEMA;
    const FILE: &str = "setpack.json";
    /// The newest is the one to have, whoever sent it.
    const PER_SERVER: bool = false;
    /// Under 100 kB.
    const TIMEOUT: Duration = Duration::from_secs(10);

    fn schema(&self) -> u32 {
        self.schema
    }

    fn older_than(&self, kept: &Self) -> bool {
        kept.newer_than(self)
    }

    fn problem(&self) -> Option<String> {
        self.units.is_empty().then(|| "it has no champions".into())
    }
}
