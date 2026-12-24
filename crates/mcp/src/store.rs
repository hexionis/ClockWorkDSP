use std::collections::VecDeque;
use std::sync::Arc;

use crate::Rendered;

const MAX_BYTES: usize = 256 * 1024 * 1024;

/// Recent renders, least recently used first.
#[derive(Debug, Default)]
pub(crate) struct Store {
    items: VecDeque<Arc<Rendered>>,
}

fn size(item: &Rendered) -> usize {
    item.audio
        .channels
        .iter()
        .map(|c| c.len() * 4)
        .sum::<usize>()
        + item.code.len()
}

impl Store {
    pub fn insert(&mut self, item: Arc<Rendered>) {
        self.items.retain(|i| i.render_id != item.render_id);
        self.items.push_back(item);
        let mut total: usize = self.items.iter().map(|i| size(i)).sum();
        while total > MAX_BYTES && self.items.len() > 1 {
            if let Some(old) = self.items.pop_front() {
                total -= size(&old);
            }
        }
    }

    pub fn get(&mut self, render_id: &str) -> Option<Arc<Rendered>> {
        let index = self.items.iter().position(|i| i.render_id == render_id)?;
        let item = self.items.remove(index)?;
        self.items.push_back(item.clone());
        Some(item)
    }
}
