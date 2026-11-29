//! Optional Windows PDH counters. Missing WDDM counters/permissions produce None.
#[cfg(windows)]
mod platform {
    use std::{collections::HashSet, ptr};
    use windows_sys::Win32::System::Performance::*;
    pub struct GpuCounters {
        query: PDH_HQUERY,
        engine: PDH_HCOUNTER,
        memory: PDH_HCOUNTER,
        warmed: bool,
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    impl GpuCounters {
        pub fn new() -> Option<Self> {
            let mut query = ptr::null_mut();
            // SAFETY: PDH writes handles into live local variables; all handles are closed by Drop.
            unsafe {
                if PdhOpenQueryW(ptr::null(), 0, &mut query) != 0 {
                    return None;
                }
                let mut engine = ptr::null_mut();
                let mut memory = ptr::null_mut();
                let _ = PdhAddEnglishCounterW(
                    query,
                    wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(),
                    0,
                    &mut engine,
                );
                let _ = PdhAddEnglishCounterW(
                    query,
                    wide(r"\GPU Process Memory(*)\Dedicated Usage").as_ptr(),
                    0,
                    &mut memory,
                );
                if engine.is_null() && memory.is_null() {
                    PdhCloseQuery(query);
                    return None;
                }
                PdhCollectQueryData(query);
                Some(Self {
                    query,
                    engine,
                    memory,
                    warmed: false,
                })
            }
        }
        pub fn sample(&mut self, pids: &[u32]) -> (Option<f64>, Option<f64>) {
            // SAFETY: query is live until this object's Drop, and sampling is single-threaded.
            if unsafe { PdhCollectQueryData(self.query) } != 0 {
                return (None, None);
            }
            let wanted: HashSet<_> = pids.iter().copied().collect();
            let belongs = |name: &str| {
                name.strip_prefix("pid_")
                    .and_then(|s| s.split('_').next())
                    .and_then(|s| s.parse::<u32>().ok())
                    .is_some_and(|pid| wanted.contains(&pid))
            };
            let engines = values(self.engine);
            let memory = values(self.memory);
            let gpu = if self.warmed {
                engines
                    .into_iter()
                    .filter(|(name, _)| belongs(name))
                    .map(|(_, v)| v.clamp(0.0, 100.0))
                    .reduce(f64::max)
            } else {
                None
            };
            let mem: Vec<_> = memory
                .into_iter()
                .filter(|(name, _)| belongs(name))
                .map(|(_, v)| v)
                .collect();
            self.warmed = true;
            (gpu, (!mem.is_empty()).then(|| mem.iter().sum()))
        }
    }
    fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
        if counter.is_null() {
            return Vec::new();
        }
        let mut bytes = 0;
        let mut count = 0;
        // SAFETY: two-call PDH buffer protocol; allocation is aligned, bounded and remains alive
        // while reading both structs and their inline strings. All statuses/bounds are checked.
        unsafe {
            if PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                ptr::null_mut(),
            ) != PDH_MORE_DATA
                || bytes > 4 * 1024 * 1024
            {
                return Vec::new();
            }
            let len = (bytes as usize).div_ceil(std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
            let mut buffer = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); len];
            if PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                buffer.as_mut_ptr(),
            ) != 0
                || count as usize > buffer.len()
            {
                return Vec::new();
            }
            let begin = buffer.as_ptr() as usize;
            let end = begin + buffer.len() * std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            buffer
                .iter()
                .take(count as usize)
                .filter_map(|item| {
                    if ![PDH_CSTATUS_VALID_DATA, PDH_CSTATUS_NEW_DATA]
                        .contains(&item.FmtValue.CStatus)
                    {
                        return None;
                    }
                    let pointer = item.szName as usize;
                    if pointer < begin || pointer >= end || !pointer.is_multiple_of(2) {
                        return None;
                    }
                    let chars =
                        std::slice::from_raw_parts(item.szName, ((end - pointer) / 2).min(2048));
                    let length = chars.iter().position(|c| *c == 0)?;
                    let value = item.FmtValue.Anonymous.doubleValue;
                    value
                        .is_finite()
                        .then(|| (String::from_utf16_lossy(&chars[..length]), value))
                })
                .collect()
        }
    }
    impl Drop for GpuCounters {
        fn drop(&mut self) {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}
#[cfg(windows)]
pub use platform::GpuCounters;
#[cfg(not(windows))]
pub struct GpuCounters;
#[cfg(not(windows))]
impl GpuCounters {
    pub fn new() -> Option<Self> {
        None
    }
    pub fn sample(&mut self, _: &[u32]) -> (Option<f64>, Option<f64>) {
        (None, None)
    }
}
