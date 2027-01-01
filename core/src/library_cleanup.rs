use std::collections::HashSet;

use crate::steamworks::LocalState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupEntry<'a> {
    pub key: &'a str,
    pub workshop_id: Option<u64>,
    pub bytes: u64,
    pub used: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnusedSummary {
    pub count: usize,
    pub bytes: u64,
}

/// Counts mods not referenced by any profile and calculates total reclaimable bytes,
/// deduplicating Workshop packages that contain multiple sub-mods (and skipping Workshop
/// package bytes if another sub-mod from the same Workshop item is still used in a profile).
pub fn unused_summary<'a>(items: impl IntoIterator<Item = CleanupEntry<'a>>) -> UnusedSummary {
    let all: Vec<CleanupEntry<'a>> = items.into_iter().collect();
    let used_ws: HashSet<u64> = all
        .iter()
        .filter(|e| e.used)
        .filter_map(|e| e.workshop_id)
        .collect();

    let mut seen_ws: HashSet<u64> = HashSet::new();
    let mut count = 0usize;
    let mut bytes = 0u64;

    for e in &all {
        if e.used {
            continue;
        }
        count += 1;
        match e.workshop_id {
            Some(id) => {
                if !used_ws.contains(&id) && seen_ws.insert(id) {
                    bytes = bytes.saturating_add(e.bytes);
                }
            }
            None => {
                bytes = bytes.saturating_add(e.bytes);
            }
        }
    }

    UnusedSummary { count, bytes }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct QueueProgress {
    pub total_items: usize,
    pub done_items: usize,
    pub active_items: usize,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub fraction: f32,
}

/// Aggregates overall download progress across a list of waiting Workshop item IDs.
pub fn aggregate_progress(waiting: &[u64], states: &[LocalState]) -> QueueProgress {
    let total_items = waiting.len();
    if total_items == 0 {
        return QueueProgress::default();
    }
    let mut done_items = 0usize;
    let mut active_items = 0usize;
    let mut downloaded_bytes = 0u64;
    let mut total_bytes = 0u64;

    for id in waiting {
        let Some(st) = states.iter().find(|s| s.id == *id) else {
            continue;
        };
        if st.installed && !st.downloading && !st.update {
            done_items += 1;
            if st.total > 0 {
                downloaded_bytes = downloaded_bytes.saturating_add(st.total);
                total_bytes = total_bytes.saturating_add(st.total);
            }
        } else {
            if st.downloading {
                active_items += 1;
            }
            if st.total > 0 {
                downloaded_bytes = downloaded_bytes.saturating_add(st.downloaded.min(st.total));
                total_bytes = total_bytes.saturating_add(st.total);
            }
        }
    }

    let fraction = if total_bytes > 0 {
        (downloaded_bytes as f64 / total_bytes as f64).clamp(0.0, 1.0) as f32
    } else {
        (done_items as f64 / total_items as f64).clamp(0.0, 1.0) as f32
    };

    QueueProgress {
        total_items,
        done_items,
        active_items,
        downloaded_bytes,
        total_bytes,
        fraction,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unused_summary_deduplicates_multi_mod_workshop_packages() {
        let items = [
            // Two sub-mods from same unused Workshop package -> count 2, bytes counted once
            CleanupEntry { key: "ws:100/a", workshop_id: Some(100), bytes: 500, used: false },
            CleanupEntry { key: "ws:100/b", workshop_id: Some(100), bytes: 500, used: false },
            // Sub-mod from Workshop package where sibling IS used -> count 1, 0 reclaimable bytes
            CleanupEntry { key: "ws:200/a", workshop_id: Some(200), bytes: 900, used: true },
            CleanupEntry { key: "ws:200/b", workshop_id: Some(200), bytes: 900, used: false },
            // Standalone local mod -> count 1, bytes added
            CleanupEntry { key: "local:c", workshop_id: None, bytes: 300, used: false },
        ];
        assert_eq!(
            unused_summary(items),
            UnusedSummary {
                count: 4,
                bytes: 800,
            }
        );
    }

    #[test]
    fn aggregate_progress_combines_bytes_and_completed_items() {
        let states = [
            LocalState {
                id: 1,
                subscribed: true,
                installed: true,
                update: false,
                downloading: false,
                downloaded: 100,
                total: 100,
            },
            LocalState {
                id: 2,
                subscribed: true,
                installed: false,
                update: false,
                downloading: true,
                downloaded: 50,
                total: 300,
            },
        ];
        let p = aggregate_progress(&[1, 2], &states);
        assert_eq!(p.total_items, 2);
        assert_eq!(p.done_items, 1);
        assert_eq!(p.active_items, 1);
        assert_eq!(p.downloaded_bytes, 150);
        assert_eq!(p.total_bytes, 400);
        assert!((p.fraction - 0.375).abs() < 0.001);
    }
}
