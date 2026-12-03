use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Cell, HighlightSpacing, Paragraph, Row, Table};

use crate::app::{App, COLUMN_CONSTRAINTS, COLUMN_SPACING, SortColumn, SortOrder};

pub fn render(frame: &mut Frame, app: &mut App) {
    let [table_area, footer_area] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());

    let block = Block::bordered()
        .title(format!(" egometior — write I/O (tracer PID: {}) ", app.tracer_pid));

    let inner = block.inner(table_area);
    let header_area = Rect {
        x: inner.x,
        y: inner.y,
        width: inner.width,
        height: inner.height.min(1),
    };
    let col_areas = Layout::horizontal(COLUMN_CONSTRAINTS)
        .spacing(COLUMN_SPACING)
        .areas::<5>(header_area);
    app.set_header_rects(col_areas);

    let header_cells = SortColumn::ALL.into_iter().map(|col| {
        if col == app.sort_column {
            let arrow = match app.sort_order {
                SortOrder::Asc => "▲",
                SortOrder::Desc => "▼",
            };
            Cell::from(format!("{} {arrow}", col.title())).style(
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            )
        } else {
            Cell::from(col.title()).style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
        }
    });
    let header = Row::new(header_cells).bottom_margin(1);

    let rows: Vec<Row> = app
        .sorted_entries()
        .into_iter()
        .map(|entry| {
            Row::new([
                Cell::from(entry.pid.to_string()),
                Cell::from(entry.comm.clone()),
                Cell::from(App::format_bytes(entry.total_bytes)),
                Cell::from(App::format_rate(entry.rate_bps)),
                Cell::from(entry.target.clone()),
            ])
        })
        .collect();

    let table = Table::new(rows, COLUMN_CONSTRAINTS)
        .header(header)
        .block(block)
        .column_spacing(COLUMN_SPACING)
        .row_highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_spacing(HighlightSpacing::Never);

    app.clamp_selection();
    frame.render_stateful_widget(table, table_area, &mut app.table_state);

    let footer = Paragraph::new(
        " q / Ctrl+C: quit | Click header (or 1-5): sort | ↑/↓/Scroll: navigate | c: clear ",
    )
    .style(Style::default().fg(Color::DarkGray));
    frame.render_widget(footer, footer_area);
}
