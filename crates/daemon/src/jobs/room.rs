//! Whether a Job's GPU memory is free now, and who holds it if not.

use super::checks::gigabytes;
use protocol::GpuUse;

/// What this Machine's memory looks like now.
#[derive(Debug, Clone, Default)]
pub struct Memory {
    /// Each NVIDIA GPU and its holders.
    pub gpus: Vec<GpuUse>,
    /// Free system memory, if known.
    pub free_system_bytes: Option<u64>,
    /// The CPU and GPU share memory (a Mac).
    pub shared: bool,
}

/// Why `needed` bytes do not fit now, or `None` when they do.
pub fn lack(needed: u64, memory: &Memory) -> Option<String> {
    let needs = gigabytes(needed);
    if memory.shared {
        return match memory.free_system_bytes {
            Some(free) if free >= needed => None,
            Some(free) => Some(format!(
                "Needs {needs}. This Mac shares its memory with the GPU, and {} is free.",
                gigabytes(free)
            )),
            None => Some(format!("Needs {needs}, and free memory is not known.")),
        };
    }
    let free = |gpu: &GpuUse| gpu.vram_total_bytes.saturating_sub(gpu.vram_used_bytes);
    let Some(best) = memory.gpus.iter().max_by_key(|gpu| free(gpu)) else {
        return Some(format!(
            "Needs {needs} of GPU memory, and Sentinal sees no GPU here."
        ));
    };
    if free(best) >= needed {
        return None;
    }
    if best.vram_total_bytes < needed {
        return Some(format!(
            "Needs {needs} of GPU memory. This GPU has {}.",
            gigabytes(best.vram_total_bytes)
        ));
    }
    let holder = best.holders.first().map(|holder| {
        let name = holder.name.as_deref().unwrap_or("a process");
        match holder.mem_bytes {
            Some(bytes) => format!("{name} (PID {}) holds {}", holder.pid, gigabytes(bytes)),
            None => format!("{name} (PID {}) is using it", holder.pid),
        }
    });
    let who = match (holder, best.unexplained_bytes) {
        (Some(holder), _) => holder,
        (None, _) => "what holds the rest is unknown".to_string(),
    };
    Some(format!(
        "Needs {needs} of GPU memory. {} is free; {who}.",
        gigabytes(free(best))
    ))
}

/// The GPU a Job that needs `needed` bytes gets, where there is a choice: the
/// one with the most free memory. Programs take the first one unless told.
pub fn choose(needed: u64, memory: &Memory) -> Option<u32> {
    if memory.shared || memory.gpus.len() < 2 {
        return None;
    }
    let free = |gpu: &GpuUse| gpu.vram_total_bytes.saturating_sub(gpu.vram_used_bytes);
    memory
        .gpus
        .iter()
        .filter(|gpu| free(gpu) >= needed)
        .max_by_key(|gpu| (free(gpu), std::cmp::Reverse(gpu.index)))
        .map(|gpu| gpu.index)
}

/// Who else holds GPU memory worth mentioning; Sentinal leaves it alone.
pub fn others(memory: &Memory) -> Option<String> {
    let held: Vec<String> = memory
        .gpus
        .iter()
        .flat_map(|gpu| &gpu.holders)
        .filter_map(|holder| {
            let bytes = holder.mem_bytes.filter(|bytes| *bytes >= 1 << 30)?;
            let name = holder.name.as_deref().unwrap_or("a process");
            Some(format!(
                "{name} (PID {}) holds {}",
                holder.pid,
                gigabytes(bytes)
            ))
        })
        .collect();
    (!held.is_empty()).then(|| format!("Still on the GPU: {}.", held.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::GpuHolder;

    const GB: u64 = 1 << 30;

    fn gpu(used: u64, holder: Option<(&str, Option<u64>)>) -> GpuUse {
        GpuUse {
            index: 0,
            vram_used_bytes: used * GB,
            vram_total_bytes: 24 * GB,
            holders: holder
                .map(|(name, mem)| GpuHolder {
                    pid: 7,
                    name: Some(name.into()),
                    command: None,
                    mem_bytes: mem.map(|gb| gb * GB),
                    session_id: None,
                })
                .into_iter()
                .collect(),
            unexplained_bytes: None,
        }
    }

    fn on(gpus: Vec<GpuUse>) -> Memory {
        Memory {
            gpus,
            ..Memory::default()
        }
    }

    #[test]
    fn free_memory_on_any_gpu_is_enough() {
        assert_eq!(lack(20 * GB, &on(vec![gpu(23, None), gpu(1, None)])), None);
    }

    #[test]
    fn the_freest_gpu_is_chosen_and_only_where_there_is_a_choice() {
        let two = |first, second| {
            on(vec![
                gpu(first, None),
                GpuUse {
                    index: 1,
                    ..gpu(second, None)
                },
            ])
        };
        assert_eq!(choose(8 * GB, &two(14, 2)), Some(1));
        assert_eq!(choose(8 * GB, &two(2, 14)), Some(0));
        assert_eq!(choose(8 * GB, &two(2, 2)), Some(0), "the first of equals");
        assert_eq!(choose(8 * GB, &two(20, 20)), None);
        assert_eq!(choose(8 * GB, &on(vec![gpu(0, None)])), None);
    }

    #[test]
    fn the_holder_is_named_and_an_unknown_one_is_called_unknown() {
        assert_eq!(
            lack(
                20 * GB,
                &on(vec![gpu(14, Some(("llama-server", Some(14))))])
            )
            .as_deref(),
            Some("Needs 20 GB of GPU memory. 10 GB is free; llama-server (PID 7) holds 14 GB.")
        );
        assert_eq!(
            lack(20 * GB, &on(vec![gpu(14, None)])).as_deref(),
            Some("Needs 20 GB of GPU memory. 10 GB is free; what holds the rest is unknown.")
        );
        assert_eq!(
            lack(40 * GB, &on(vec![gpu(0, None)])).as_deref(),
            Some("Needs 40 GB of GPU memory. This GPU has 24 GB.")
        );
    }

    #[test]
    fn no_gpu_is_a_reason_except_on_a_mac_which_shares_its_memory() {
        assert!(lack(GB, &on(Vec::new())).is_some_and(|text| text.contains("sees no GPU")));
        let mac = |free| Memory {
            gpus: Vec::new(),
            free_system_bytes: free,
            shared: true,
        };
        assert_eq!(lack(8 * GB, &mac(Some(9 * GB))), None);
        assert!(lack(8 * GB, &mac(Some(4 * GB))).is_some_and(|text| text.contains("4 GB is free")));
        assert!(lack(8 * GB, &mac(None)).is_some());
    }
}
