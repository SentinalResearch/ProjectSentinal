//! Who holds each GPU's memory (J1, `docs/JOB_QUEUE_DESIGN.md`).

use crate::gpu_smi::GpuProcess;
use protocol::{GpuHolder, GpuMetrics, GpuUse, Process, SessionId};
use std::collections::HashMap;

/// Join the driver's per-GPU processes with the process table and the
/// Sessions' process trees.
pub fn gpu_use(
    gpus: &[GpuMetrics],
    using: &[GpuProcess],
    processes: &[Process],
    trees: &[(SessionId, Vec<Process>)],
) -> Vec<GpuUse> {
    let session_of = sessions_by_pid(trees);
    gpus.iter()
        .map(|gpu| {
            let mut holders = using
                .iter()
                .filter(|entry| entry.gpu_index == gpu.index)
                .map(|entry| {
                    let process = processes.iter().find(|process| process.pid == entry.pid);
                    GpuHolder {
                        pid: entry.pid,
                        name: process.map(|process| process.name.clone()),
                        command: process.and_then(|process| {
                            watcher::redact::command_line_shown(&process.cmdline)
                        }),
                        mem_bytes: entry.mem_bytes,
                        session_id: session_of.get(&entry.pid).copied(),
                    }
                })
                .collect::<Vec<_>>();
            holders.sort_by_key(|holder| (std::cmp::Reverse(holder.mem_bytes), holder.pid));
            GpuUse {
                index: gpu.index,
                vram_used_bytes: gpu.vram_used_bytes,
                vram_total_bytes: gpu.vram_total_bytes,
                unexplained_bytes: unexplained(gpu.vram_used_bytes, &holders),
                holders,
            }
        })
        .collect()
}

/// Memory no listed process accounts for; unknown if any process's is.
fn unexplained(used: u64, holders: &[GpuHolder]) -> Option<u64> {
    holders
        .iter()
        .try_fold(0_u64, |total, holder| {
            Some(total.saturating_add(holder.mem_bytes?))
        })
        .map(|held| used.saturating_sub(held))
}

/// Each process's Session. A Session started inside another one belongs to
/// the inner, smaller tree.
fn sessions_by_pid(trees: &[(SessionId, Vec<Process>)]) -> HashMap<u32, SessionId> {
    let mut largest_first = trees.iter().collect::<Vec<_>>();
    largest_first.sort_by_key(|(id, tree)| (std::cmp::Reverse(tree.len()), *id));
    largest_first
        .into_iter()
        .flat_map(|(id, tree)| tree.iter().map(|process| (process.pid, *id)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{ProcessState, Timestamp};

    const GB: u64 = 1 << 30;

    fn gpu(index: u32, used: u64) -> GpuMetrics {
        GpuMetrics {
            index,
            util_percent: 90.0,
            vram_used_bytes: used,
            vram_total_bytes: 16 * GB,
            temp_c: None,
        }
    }

    fn uses(gpu_index: u32, pid: u32, mem_bytes: Option<u64>) -> GpuProcess {
        GpuProcess {
            gpu_index,
            pid,
            mem_bytes,
        }
    }

    fn process(pid: u32, words: &[&str]) -> Process {
        Process {
            pid,
            parent_pid: None,
            name: words[0].into(),
            cmdline: words.iter().map(|word| (*word).into()).collect(),
            state: ProcessState::Running,
            cpu_percent: 0.0,
            rss_bytes: 0,
            gpu_mem_bytes: None,
            started_at: Timestamp(0),
        }
    }

    #[test]
    fn holders_carry_their_session_and_a_redacted_command() {
        let train = process(10, &["python", "train.py", "--api-key", "abc"]);
        let other = process(20, &["ollama", "runner"]);
        let trees = vec![(SessionId(3), vec![train.clone()])];
        let result = gpu_use(
            &[gpu(0, 12 * GB)],
            &[uses(0, 20, Some(2 * GB)), uses(0, 10, Some(9 * GB))],
            &[train, other],
            &trees,
        );
        assert_eq!(result.len(), 1);
        let [first, second] = result[0].holders.as_slice() else {
            unreachable!("two holders")
        };
        assert_eq!(first.session_id, Some(SessionId(3)));
        assert_eq!(
            first.command.as_deref(),
            Some("python train.py --api-key [redacted]")
        );
        assert_eq!((second.pid, second.session_id), (20, None));
        assert_eq!(result[0].unexplained_bytes, Some(GB));
    }

    #[test]
    fn an_unreported_or_invisible_process_stays_unknown() {
        let result = gpu_use(
            &[gpu(0, 4 * GB), gpu(1, GB)],
            &[uses(0, 99, None)],
            &[],
            &[],
        );
        let holder = &result[0].holders[0];
        assert_eq!((&holder.name, &holder.command), (&None, &None));
        assert_eq!(result[0].unexplained_bytes, None);
        // In use, and nothing explains it.
        assert!(result[1].holders.is_empty());
        assert_eq!(result[1].unexplained_bytes, Some(GB));
    }

    #[test]
    fn a_session_inside_another_owns_its_own_processes() {
        let (outer, inner) = (process(1, &["zsh"]), process(2, &["python"]));
        let trees = vec![
            (SessionId(2), vec![inner.clone()]),
            (SessionId(1), vec![outer, inner]),
        ];
        assert_eq!(sessions_by_pid(&trees).get(&2), Some(&SessionId(2)));
    }
}
