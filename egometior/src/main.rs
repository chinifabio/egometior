mod app;
mod ui;

use std::fs;
use std::io::stdout;
use std::time::{Duration, Instant};

use aya::maps::{HashMap, MapData};
use aya::programs::TracePoint;
use aya::EbpfLoader;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
    MouseButton, MouseEventKind,
};
use crossterm::execute;
use egometior_common::IoKey;
use ratatui::DefaultTerminal;

use crate::app::{App, SortColumn};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let my_pid = std::process::id();

    // Carica il bytecode eBPF imposta TRACER_PID prima di caricarlo nel kernel
    let mut bpf = EbpfLoader::new()
        .override_global("TRACER_PID", &my_pid, true)
        .load(aya::include_bytes_aligned!(concat!(
            env!("OUT_DIR"),
            "/egometior"
        )))?;

    let program: &mut TracePoint = bpf.program_mut("egometior").unwrap().try_into()?;
    program.load()?;
    program.attach("syscalls", "sys_enter_write")?;

    let mut io_stats: HashMap<_, IoKey, u64> = HashMap::try_from(bpf.map_mut("IO_STATS").unwrap())?;

    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(stdout(), DisableMouseCapture);
        ratatui::restore();
        original_hook(info);
    }));

    let mut terminal = ratatui::init();
    if let Err(err) = execute!(stdout(), EnableMouseCapture) {
        ratatui::restore();
        return Err(err.into());
    }

    let result = run_tui(&mut terminal, &mut io_stats, my_pid);

    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn run_tui(
    terminal: &mut DefaultTerminal,
    io_stats: &mut HashMap<&mut MapData, IoKey, u64>,
    tracer_pid: u32,
) -> anyhow::Result<()> {
    let mut app = App::new(tracer_pid);
    let sample_interval = Duration::from_secs(1);
    let mut last_sample = Instant::now();

    terminal.draw(|f| ui::render(f, &mut app))?;

    loop {
        let timeout = sample_interval
            .saturating_sub(last_sample.elapsed())
            .min(Duration::from_millis(50));

        if event::poll(timeout)? {
            let mut dirty = false;
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.select_prev();
                        dirty = true;
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        app.select_next();
                        dirty = true;
                    }
                    KeyCode::Char('c') => {
                        app.clear();
                        dirty = true;
                    }
                    KeyCode::Char(c @ '1'..='5') => {
                        let idx = (c as usize) - ('1' as usize);
                        app.sort_by(SortColumn::ALL[idx]);
                        dirty = true;
                    }
                    _ => {}
                },
                Event::Mouse(mouse) => match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) => {
                        if app.handle_header_click(mouse.column, mouse.row) {
                            dirty = true;
                        }
                    }
                    MouseEventKind::ScrollUp => {
                        app.select_prev();
                        dirty = true;
                    }
                    MouseEventKind::ScrollDown => {
                        app.select_next();
                        dirty = true;
                    }
                    _ => {}
                },
                Event::Resize(_, _) => {
                    dirty = true;
                }
                _ => {}
            }

            if dirty {
                terminal.draw(|f| ui::render(f, &mut app))?;
            }
        }

        let elapsed = last_sample.elapsed();
        if elapsed >= sample_interval {
            sample_bpf_map(io_stats, &mut app, elapsed.as_secs_f64());
            last_sample = Instant::now();
            terminal.draw(|f| ui::render(f, &mut app))?;
        }
    }

    Ok(())
}

fn sample_bpf_map(
    io_stats: &mut HashMap<&mut MapData, IoKey, u64>,
    app: &mut App,
    elapsed_secs: f64,
) {
    let keys: Vec<IoKey> = io_stats.keys().filter_map(Result::ok).collect();
    let mut samples = Vec::with_capacity(keys.len());

    for key in keys {
        if let Ok(bytes) = io_stats.get(&key, 0) {
            let _ = io_stats.remove(&key);
            if bytes == 0 {
                continue;
            }
            let comm = fs::read_to_string(format!("/proc/{}/comm", key.pid))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let target = fs::read_link(format!("/proc/{}/fd/{}", key.pid, key.fd))
                .ok()
                .map(|p| p.display().to_string());
            samples.push((key, bytes, comm, target));
        }
    }

    app.apply_samples(samples, elapsed_secs);
}
