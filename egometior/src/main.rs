use aya::{maps::HashMap, programs::TracePoint, EbpfLoader};
use egometior_common::IoKey;
use std::{fs, time::Duration};
use tokio::time;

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
    let mut interval = time::interval(Duration::from_secs(2));

    println!("Tracing avviato (PID tracer: {}). Ctrl+C per uscire.", my_pid);

    loop {
        interval.tick().await;
        println!("--- Snapshot I/O (write) ---");

        // Raccolgo le chiavi per poi rimuoverle o leggerne il delta
        let keys: Vec<IoKey> = io_stats.keys().filter_map(Result::ok).collect();

        for key in keys {
            if let Ok(bytes) = io_stats.get(&key, 0) {
                if bytes == 0 {
                    continue;
                }

                // Risolvo il nome del processo e il target dell'FD da /proc
                let comm = fs::read_to_string(format!("/proc/{}/comm", key.pid))
                    .unwrap_or_else(|_| "unknown".into())
                    .trim()
                    .to_string();

                let fd_target = fs::read_link(format!("/proc/{}/fd/{}", key.pid, key.fd))
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| "closed/unknown".into());

                println!(
                    "PID: {:<6} ({:<15}) | FD: {:<3} | Bytes: {:<10} | Target: {}",
                    key.pid, comm, key.fd, bytes, fd_target
                );

                // Rimuovo la chiave per azzerare il delta al prossimo tick senza accumulare processi terminati
                let _ = io_stats.remove(&key);
            }
        }
    }
}