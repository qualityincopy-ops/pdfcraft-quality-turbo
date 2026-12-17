//! Quality Turbo: bounded page-level parallelism on desktop. Estimates are not RSS limits.
pub(crate) fn workers(pages: usize, estimated_bytes: usize) -> usize {
    if cfg!(target_arch = "wasm32") || pages < 2 { return 1; }
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let requested = std::env::var("PDFCRAFT_TURBO_THREADS").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(cores).clamp(1, cores.max(1));
    let budget = work_budget();
    cores.min(requested).min(pages).min(budget / estimated_bytes.max(1)).max(1)
}

pub(crate) fn work_budget() -> usize {
    let mib = std::env::var("PDFCRAFT_TURBO_WORK_MB").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(6144).clamp(256, 10240);
    mib.saturating_mul(1 << 20)
}
