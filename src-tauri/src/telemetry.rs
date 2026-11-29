//! Optional process/system sampling. No polling is performed before a game is detected.
use crate::session::{TelemetrySample, now};
use sysinfo::{Pid, System};

pub fn sample(system: &mut System, pids: &[Pid], warmed: bool) -> TelemetrySample {
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(pids),
        false,
        sysinfo::ProcessRefreshKind::nothing()
            .with_memory()
            .with_cpu(),
    );
    system.refresh_memory();
    system.refresh_cpu_usage();
    let cpu_count = system.cpus().len().max(1) as f64;
    let mut ram = 0_u64;
    let mut cpu = 0.0;
    let mut found = false;
    for pid in pids {
        if let Some(process) = system.process(*pid) {
            found = true;
            ram = ram.saturating_add(process.memory());
            cpu += f64::from(process.cpu_usage());
        }
    }
    TelemetrySample {
        timestamp: now(),
        game_cpu_percent: (found && warmed).then_some((cpu / cpu_count).clamp(0.0, 100.0)),
        game_ram_bytes: found.then_some(ram as f64),
        system_cpu_percent: warmed.then_some(f64::from(system.global_cpu_usage())),
        system_ram_bytes: Some(system.used_memory() as f64),
        gpu_percent: None,
        gpu_memory_bytes: None,
    }
}
