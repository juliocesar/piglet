//! Decides which matches a query gets, and in what order.

pub mod exact;
pub mod typo;

use crate::model::{Hit, Order};
use crate::store::{Store, StoreError};

const LIMIT: usize = 20;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Results {
    /// In printing order: oldest first by date, so the newest ends up just above the prompt, or best first by relevance.
    pub hits: Vec<Hit>,
    /// Nothing matched exactly, so these are the closest ones.
    pub similar: bool,
}

/// Similar words are only tried when nothing matches exactly, so that they never crowd out exact matches.
pub fn search(store: &Store, query: &str, order: Order) -> Result<Results, StoreError> {
    let terms: Vec<&str> = query.split_whitespace().collect();
    let Some(fts_query) = exact::fts_query(&terms) else {
        return Ok(Results::default());
    };
    let mut hits = exact::find(store, &fts_query, order, LIMIT)?;
    let similar = hits.is_empty();
    if similar {
        hits = typo::find(&store.load()?, &terms, LIMIT);
    }
    if order == Order::Date {
        hits.sort_by(|a, b| (&a.date_added, &b.guid).cmp(&(&b.date_added, &a.guid)));
    }
    Ok(Results {
        similar: similar && !hits.is_empty(),
        hits,
    })
}
