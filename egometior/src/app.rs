use std::cmp::Ordering;
use std::collections::HashMap;

use egometior_common::IoKey;
use ratatui::layout::{Constraint, Rect};
use ratatui::widgets::TableState;

pub const COLUMN_SPACING: u16 = 1;

pub const COLUMN_CONSTRAINTS: [Constraint; 5] = [
    Constraint::Length(8),
    Constraint::Length(18),
    Constraint::Length(16),
    Constraint::Length(15),
    Constraint::Fill(1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortColumn {
    Pid,
    Process,
    TotalBytes,
    Rate,
    Target,
}

impl SortColumn {
    pub const ALL: [SortColumn; 5] = [
        Self::Pid,
        Self::Process,
        Self::TotalBytes,
        Self::Rate,
        Self::Target,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Pid => "PID",
            Self::Process => "Process",
            Self::TotalBytes => "Total Written",
            Self::Rate => "Rate",
            Self::Target => "Target",
        }
    }

    pub fn default_order(self) -> SortOrder {
        match self {
            Self::TotalBytes | Self::Rate => SortOrder::Desc,
            Self::Pid | Self::Process | Self::Target => SortOrder::Asc,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

impl SortOrder {
    pub fn toggle(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
}

#[derive(Clone, Debug)]
pub struct IoEntry {
    pub pid: u32,
    pub fd: u32,
    pub comm: String,
    pub total_bytes: u64,
    pub rate_bps: f64,
    pub target: String,
}

pub struct App {
    pub tracer_pid: u32,
    entries: HashMap<IoKey, IoEntry>,
    pub sort_column: SortColumn,
    pub sort_order: SortOrder,
    pub table_state: TableState,
    header_rects: [Rect; 5],
}

impl App {
    pub fn new(tracer_pid: u32) -> Self {
        Self {
            tracer_pid,
            entries: HashMap::new(),
            sort_column: SortColumn::Rate,
            sort_order: SortOrder::Desc,
            table_state: TableState::default(),
            header_rects: [Rect::ZERO; 5],
        }
    }

    pub fn apply_samples(
        &mut self,
        samples: impl IntoIterator<Item = (IoKey, u64, Option<String>, Option<String>)>,
        elapsed_secs: f64,
    ) {
        for entry in self.entries.values_mut() {
            entry.rate_bps = 0.0;
        }

        let elapsed = elapsed_secs.max(1e-6);

        for (key, delta, comm_opt, target_opt) in samples {
            if delta == 0 {
                continue;
            }

            let rate_bps = delta as f64 / elapsed;
            match self.entries.get_mut(&key) {
                Some(entry) => {
                    entry.total_bytes = entry.total_bytes.saturating_add(delta);
                    entry.rate_bps = rate_bps;
                    if let Some(comm) = comm_opt {
                        entry.comm = comm;
                    }
                    if let Some(target) = target_opt {
                        entry.target = target;
                    }
                }
                None => {
                    self.entries.insert(
                        key,
                        IoEntry {
                            pid: key.pid,
                            fd: key.fd,
                            comm: comm_opt.unwrap_or_else(|| "unknown".to_string()),
                            total_bytes: delta,
                            rate_bps,
                            target: target_opt.unwrap_or_else(|| "closed/unknown".to_string()),
                        },
                    );
                }
            }
        }
    }

    pub fn sorted_entries(&self) -> Vec<&IoEntry> {
        let mut items: Vec<&IoEntry> = self.entries.values().collect();
        items.sort_by(|a, b| {
            let primary = match self.sort_column {
                SortColumn::Pid => a.pid.cmp(&b.pid),
                SortColumn::Process => cmp_ascii_case_insensitive(&a.comm, &b.comm),
                SortColumn::TotalBytes => a.total_bytes.cmp(&b.total_bytes),
                SortColumn::Rate => a.rate_bps.total_cmp(&b.rate_bps),
                SortColumn::Target => a.target.cmp(&b.target),
            };
            let ordered = match self.sort_order {
                SortOrder::Asc => primary,
                SortOrder::Desc => primary.reverse(),
            };
            ordered
                .then_with(|| b.total_bytes.cmp(&a.total_bytes))
                .then_with(|| a.pid.cmp(&b.pid))
                .then_with(|| a.fd.cmp(&b.fd))
        });
        items
    }

    pub fn sort_by(&mut self, col: SortColumn) {
        if self.sort_column == col {
            self.sort_order = self.sort_order.toggle();
        } else {
            self.sort_column = col;
            self.sort_order = col.default_order();
        }
    }

    pub fn set_header_rects(&mut self, rects: [Rect; 5]) {
        self.header_rects = rects;
    }

    pub fn handle_header_click(&mut self, col: u16, row: u16) -> bool {
        for (sort_col, rect) in SortColumn::ALL.into_iter().zip(self.header_rects) {
            if rect.height > 0 && row == rect.y && col >= rect.x && col < rect.right() {
                self.sort_by(sort_col);
                return true;
            }
        }
        false
    }

    pub fn select_next(&mut self) {
        let len = self.entries.len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let next = match self.table_state.selected() {
            Some(i) => (i + 1) % len,
            None => 0,
        };
        self.table_state.select(Some(next));
    }

    pub fn select_prev(&mut self) {
        let len = self.entries.len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let prev = match self.table_state.selected() {
            Some(0) | None => len - 1,
            Some(i) => i - 1,
        };
        self.table_state.select(Some(prev));
    }

    pub fn clamp_selection(&mut self) {
        let len = self.entries.len();
        if len == 0 {
            self.table_state.select(None);
        } else if let Some(selected) = self.table_state.selected()
            && selected >= len
        {
            self.table_state.select(Some(len - 1));
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.table_state.select(None);
    }

    pub fn format_bytes(bytes: u64) -> String {
        const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
        if bytes < 1024 {
            return format!("{bytes} B");
        }
        let mut value = bytes as f64;
        let mut unit_idx = 0;
        while value >= 1024.0 && unit_idx + 1 < UNITS.len() {
            value /= 1024.0;
            unit_idx += 1;
        }
        format!("{value:.2} {}", UNITS[unit_idx])
    }

    pub fn format_rate(bps: f64) -> String {
        const UNITS: [&str; 5] = ["B/s", "KiB/s", "MiB/s", "GiB/s", "TiB/s"];
        if !bps.is_finite() || bps <= 0.0 {
            return "0 B/s".to_string();
        }
        if bps < 1024.0 {
            return format!("{bps:.0} B/s");
        }
        let mut value = bps;
        let mut unit_idx = 0;
        while value >= 1024.0 && unit_idx + 1 < UNITS.len() {
            value /= 1024.0;
            unit_idx += 1;
        }
        format!("{value:.2} {}", UNITS[unit_idx])
    }
}

fn cmp_ascii_case_insensitive(a: &str, b: &str) -> Ordering {
    for (ba, bb) in a.bytes().zip(b.bytes()) {
        let cmp = ba.to_ascii_lowercase().cmp(&bb.to_ascii_lowercase());
        if cmp != Ordering::Equal {
            return cmp;
        }
    }
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(pid: u32, fd: u32) -> IoKey {
        IoKey { pid, fd }
    }

    #[test]
    fn formats_bytes_and_rates() {
        assert_eq!(App::format_bytes(0), "0 B");
        assert_eq!(App::format_bytes(512), "512 B");
        assert_eq!(App::format_bytes(1536), "1.50 KiB");
        assert_eq!(App::format_bytes(2 * 1024 * 1024), "2.00 MiB");

        assert_eq!(App::format_rate(0.0), "0 B/s");
        assert_eq!(App::format_rate(-5.0), "0 B/s");
        assert_eq!(App::format_rate(512.0), "512 B/s");
        assert_eq!(App::format_rate(1536.0), "1.50 KiB/s");
        assert_eq!(App::format_rate(2.5 * 1024.0 * 1024.0), "2.50 MiB/s");
    }

    #[test]
    fn apply_samples_accumulates_resets_idle_rate_and_preserves_names() {
        let mut app = App::new(1);

        app.apply_samples(
            [
                (
                    key(10, 1),
                    2048,
                    Some("bash".to_string()),
                    Some("/tmp/a.log".to_string()),
                ),
                (key(20, 2), 0, Some("ignored".to_string()), None),
            ],
            2.0,
        );

        let entries = app.sorted_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].total_bytes, 2048);
        assert_eq!(entries[0].rate_bps, 1024.0);
        assert_eq!(entries[0].comm, "bash");
        assert_eq!(entries[0].target, "/tmp/a.log");

        // Second tick: PID 10 has no writes (rate should reset to 0), PID 30 has writes with None metadata
        app.apply_samples([(key(30, 3), 500, None, None)], 1.0);
        let by_pid: HashMap<u32, &IoEntry> =
            app.sorted_entries().into_iter().map(|e| (e.pid, e)).collect();
        assert_eq!(by_pid[&10].total_bytes, 2048);
        assert_eq!(by_pid[&10].rate_bps, 0.0);
        assert_eq!(by_pid[&30].comm, "unknown");
        assert_eq!(by_pid[&30].target, "closed/unknown");

        // Third tick: PID 10 writes again after exiting (None comm/target preserves last known values)
        app.apply_samples([(key(10, 1), 1000, None, None)], 1.0);
        let by_pid: HashMap<u32, &IoEntry> =
            app.sorted_entries().into_iter().map(|e| (e.pid, e)).collect();
        assert_eq!(by_pid[&10].total_bytes, 3048);
        assert_eq!(by_pid[&10].rate_bps, 1000.0);
        assert_eq!(by_pid[&10].comm, "bash");
        assert_eq!(by_pid[&10].target, "/tmp/a.log");
    }

    #[test]
    fn sorts_by_all_columns_and_orders() {
        let mut app = App::new(1);
        app.apply_samples(
            [
                (
                    key(200, 1),
                    100,
                    Some("zebra".to_string()),
                    Some("/var/log/z".to_string()),
                ),
                (
                    key(100, 1),
                    500,
                    Some("Alpha".to_string()),
                    Some("/tmp/a".to_string()),
                ),
                (
                    key(300, 1),
                    300,
                    Some("mid".to_string()),
                    Some("/etc/m".to_string()),
                ),
            ],
            1.0,
        );

        let pids = |app: &App| -> Vec<u32> {
            app.sorted_entries().into_iter().map(|e| e.pid).collect()
        };

        // Default: Rate Desc
        assert_eq!(pids(&app), vec![100, 300, 200]);

        app.sort_by(SortColumn::Pid); // Asc
        assert_eq!(pids(&app), vec![100, 200, 300]);
        app.sort_by(SortColumn::Pid); // Desc
        assert_eq!(pids(&app), vec![300, 200, 100]);

        app.sort_by(SortColumn::Process); // Asc (case-insensitive)
        assert_eq!(pids(&app), vec![100, 300, 200]);
        app.sort_by(SortColumn::Process); // Desc
        assert_eq!(pids(&app), vec![200, 300, 100]);

        app.sort_by(SortColumn::TotalBytes); // Desc
        assert_eq!(pids(&app), vec![100, 300, 200]);
        app.sort_by(SortColumn::TotalBytes); // Asc
        assert_eq!(pids(&app), vec![200, 300, 100]);

        app.sort_by(SortColumn::Rate); // Desc
        assert_eq!(pids(&app), vec![100, 300, 200]);
        app.sort_by(SortColumn::Rate); // Asc
        assert_eq!(pids(&app), vec![200, 300, 100]);

        app.sort_by(SortColumn::Target); // Asc
        assert_eq!(pids(&app), vec![300, 100, 200]);
        app.sort_by(SortColumn::Target); // Desc
        assert_eq!(pids(&app), vec![200, 100, 300]);
    }

    #[test]
    fn header_click_updates_sort_and_ignores_outside_clicks() {
        let mut app = App::new(1);
        app.set_header_rects([
            Rect::new(1, 1, 8, 1),
            Rect::new(10, 1, 18, 1),
            Rect::new(29, 1, 16, 1),
            Rect::new(46, 1, 15, 1),
            Rect::new(62, 1, 30, 1),
        ]);

        // Outside header row or in spacing gap
        assert!(!app.handle_header_click(1, 0));
        assert!(!app.handle_header_click(1, 2));
        assert!(!app.handle_header_click(9, 1));
        assert_eq!(app.sort_column, SortColumn::Rate);
        assert_eq!(app.sort_order, SortOrder::Desc);

        // Click Process header
        assert!(app.handle_header_click(10, 1));
        assert_eq!(app.sort_column, SortColumn::Process);
        assert_eq!(app.sort_order, SortOrder::Asc);

        // Repeat click toggles direction
        assert!(app.handle_header_click(27, 1));
        assert_eq!(app.sort_column, SortColumn::Process);
        assert_eq!(app.sort_order, SortOrder::Desc);

        // Click PID, TotalBytes, Rate, Target
        assert!(app.handle_header_click(1, 1));
        assert_eq!(app.sort_column, SortColumn::Pid);
        assert_eq!(app.sort_order, SortOrder::Asc);

        assert!(app.handle_header_click(29, 1));
        assert_eq!(app.sort_column, SortColumn::TotalBytes);
        assert_eq!(app.sort_order, SortOrder::Desc);

        assert!(app.handle_header_click(46, 1));
        assert_eq!(app.sort_column, SortColumn::Rate);
        assert_eq!(app.sort_order, SortOrder::Desc);

        assert!(app.handle_header_click(62, 1));
        assert_eq!(app.sort_column, SortColumn::Target);
        assert_eq!(app.sort_order, SortOrder::Asc);
    }
}
