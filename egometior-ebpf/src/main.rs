#![no_std]
#![no_main]

use aya_ebpf::{helpers::bpf_get_current_pid_tgid, macros::{map, tracepoint}, maps::HashMap, programs::TracePointContext};
use egometior_common::IoKey;

#[unsafe(no_mangle)]
static TRACER_PID: u32 = 0;

#[map]
static IO_STATS: HashMap<IoKey, u64> = HashMap::with_max_entries(10240, 0);

#[tracepoint]
pub fn egometior(ctx: TracePointContext) -> u32 {
    match try_egometior(ctx) {
        Ok(ret) => ret,
        Err(ret) => ret,
    }
}

fn try_egometior(ctx: TracePointContext) -> Result<u32, u32> {// I 32 bit alti di pid_tgid sono il PID del processo (TGID in terminologia kernel)
    let pid = (bpf_get_current_pid_tgid() >> 32) as u32;

    // Ignora il nostro stesso processo
    let tracer_pid = unsafe { core::ptr::read_volatile(&TRACER_PID) };
    if pid == tracer_pid {
        return Ok(0);
    }

    // Offset presi dal tuo /sys/kernel/tracing/events/syscalls/sys_enter_write/format
    let fd = unsafe { ctx.read_at::<u64>(16).map_err(|_| 1u32)? } as u32;
    let count: u64 = unsafe { ctx.read_at(32).map_err(|_| 1u32)? };

    let key = IoKey { pid, fd };

    unsafe {
        if let Some(bytes) = IO_STATS.get_ptr_mut(&key) {
            *bytes += count;
        } else {
            let _ = IO_STATS.insert(&key, &count, 0);
        }
    }

    Ok(0)
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[unsafe(link_section = "license")]
#[unsafe(no_mangle)]
static LICENSE: [u8; 13] = *b"Dual MIT/GPL\0";
