//! Page history and address suggestions.

use super::*;

pub(super) fn run(state: &mut MockState, command: EngineCommand) {
    match command {
        EngineCommand::HistoryList {
            request_id,
            query,
            offset,
            limit,
        } => {
            let query = query.trim().to_ascii_lowercase();
            let entries: Vec<HistoryEntry> = state
                .history
                .iter()
                .filter(|entry| {
                    query.is_empty()
                        || entry.url.to_ascii_lowercase().contains(&query)
                        || entry.title.to_ascii_lowercase().contains(&query)
                })
                .skip(offset as usize)
                .take(limit.min(1000) as usize)
                .cloned()
                .collect();
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            enqueue(
                state,
                Instant::now(),
                None,
                EngineEvent::HistoryListResult {
                    request_id,
                    entries,
                },
            );
        }
        EngineCommand::HistoryRemove { request_id, url } => {
            state.history.retain(|entry| entry.url != url);
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        EngineCommand::ConfigureSearch {
            request_id,
            engine,
            suggestions,
        } => {
            state.search_engine = engine;
            state.suggestions_enabled = suggestions;
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        EngineCommand::AutocompleteQuery {
            request_id,
            query,
            limit,
        } => {
            let q = query.trim().to_ascii_lowercase();
            let mut entries: Vec<AutocompleteEntry> = state
                .history
                .iter()
                .filter(|entry| {
                    q.is_empty()
                        || entry.url.to_ascii_lowercase().contains(&q)
                        || entry.title.to_ascii_lowercase().contains(&q)
                })
                .take(limit.min(20) as usize)
                .map(|entry| AutocompleteEntry {
                    url: entry.url.clone(),
                    title: entry.title.clone(),
                    subtitle: host_of_url(&entry.url).unwrap_or("History").to_string(),
                    source: AutocompleteSource::History,
                })
                .collect();
            if state.suggestions_enabled && !q.is_empty() {
                entries.push(AutocompleteEntry {
                    url: format!("https://www.duckduckgo.com/?q={}", q.replace(' ', "%20")),
                    title: format!("Search {} for “{q}”", state.search_engine),
                    subtitle: "Search suggestion".to_string(),
                    source: AutocompleteSource::Search,
                });
            }
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            enqueue(
                state,
                Instant::now(),
                None,
                EngineEvent::AutocompleteResults {
                    request_id,
                    entries,
                },
            );
        }
        _ => unreachable!("not a command of this module"),
    }
}
