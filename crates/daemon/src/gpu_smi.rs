//! NVIDIA GPU sampling through `nvidia-smi`, used when the daemon is built
//! without NVML (release workers are static binaries that cannot load it).

use protocol::{Gpu, GpuMetrics};
use std::{
    collections::HashMap,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_millis(1_500);
const MIB: u64 = 1024 * 1024;
const GPU_QUERY: &str =
    "--query-gpu=index,uuid,name,utilization.gpu,memory.used,memory.total,temperature.gpu";

/// One process using one GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuProcess {
    /// Zero-based index of the GPU.
    pub gpu_index: u32,
    /// Operating system process ID.
    pub pid: u32,
    /// Its memory on that GPU; `None` when the driver does not say.
    pub mem_bytes: Option<u64>,
}

/// Utilisation and memory for every GPU, plus the processes using each.
/// Empty when `nvidia-smi` is missing, fails, or times out.
pub fn snapshot() -> (Vec<GpuMetrics>, Vec<GpuProcess>) {
    let Some(text) = run(&[GPU_QUERY, "--format=csv,noheader,nounits"]) else {
        return (Vec::new(), Vec::new());
    };
    let gpus = parse_gpus(&text);
    let processes = run(&[
        "--query-compute-apps=gpu_uuid,pid,used_memory",
        "--format=csv,noheader,nounits",
    ])
    .map(|text| parse_apps(&text, &gpus))
    .unwrap_or_default();
    (gpus.into_iter().map(|gpu| gpu.metrics).collect(), processes)
}

/// Each GPU's name and total memory, for the static Machine description.
pub fn inventory() -> Vec<Gpu> {
    run(&[GPU_QUERY, "--format=csv,noheader,nounits"])
        .map(|text| {
            parse_gpus(&text)
                .into_iter()
                .map(|gpu| Gpu {
                    name: gpu.name,
                    vram_bytes: Some(gpu.metrics.vram_total_bytes),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn run(args: &[&str]) -> Option<String> {
    let mut child = Command::new("nvidia-smi")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if started.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let output = child.wait_with_output().ok()?;
    String::from_utf8(output.stdout).ok()
}

struct GpuRow {
    metrics: GpuMetrics,
    name: String,
    uuid: String,
}

/// `index, uuid, name, util %, used MiB, total MiB, temp °C` rows.
fn parse_gpus(text: &str) -> Vec<GpuRow> {
    text.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(',').map(str::trim).collect();
            let [index, uuid, name, util, used, total, temp] = fields.as_slice() else {
                return None;
            };
            Some(GpuRow {
                metrics: GpuMetrics {
                    index: index.parse().ok()?,
                    util_percent: util.parse().unwrap_or(0.0),
                    vram_used_bytes: used.parse::<u64>().ok()?.saturating_mul(MIB),
                    vram_total_bytes: total.parse::<u64>().ok()?.saturating_mul(MIB),
                    temp_c: temp.parse().ok(),
                },
                name: (*name).to_owned(),
                uuid: (*uuid).to_owned(),
            })
        })
        .collect()
}

/// `gpu uuid, pid, used MiB` rows. The memory is `[N/A]` where the driver does
/// not report it by process, such as under Windows; the process is still listed.
fn parse_apps(text: &str, gpus: &[GpuRow]) -> Vec<GpuProcess> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(',').map(str::trim);
            let (uuid, pid, used) = (fields.next()?, fields.next()?, fields.next()?);
            Some(GpuProcess {
                gpu_index: gpus.iter().find(|gpu| gpu.uuid == uuid)?.metrics.index,
                pid: pid.parse().ok()?,
                mem_bytes: used
                    .parse::<u64>()
                    .ok()
                    .map(|used| used.saturating_mul(MIB)),
            })
        })
        .collect()
}

/// Known GPU memory by process ID, summed over GPUs.
pub fn memory_by_pid(processes: &[GpuProcess]) -> HashMap<u32, u64> {
    let mut by_pid = HashMap::new();
    for process in processes {
        if let Some(bytes) = process.mem_bytes {
            let total = by_pid.entry(process.pid).or_insert(0_u64);
            *total = total.saturating_add(bytes);
        }
    }
    by_pid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_gpu_row_and_skips_unavailable_values() {
        let gpus = parse_gpus(
            "0, GPU-aa, NVIDIA GeForce RTX 5060 Ti, 95, 21914, 24576, 71\n\
             1, GPU-bb, NVIDIA GeForce RTX 5060 Ti, [N/A], 151, 8151, [N/A]\n\
             garbage line\n",
        );
        assert_eq!(gpus.len(), 2);
        let first = &gpus[0].metrics;
        assert_eq!(gpus[0].name, "NVIDIA GeForce RTX 5060 Ti");
        assert_eq!(first.index, 0);
        assert_eq!(first.util_percent, 95.0);
        assert_eq!(first.vram_used_bytes, 21_914 * MIB);
        assert_eq!(first.vram_total_bytes, 24_576 * MIB);
        assert_eq!(first.temp_c, Some(71.0));
        assert_eq!(gpus[1].metrics.util_percent, 0.0);
        assert_eq!(gpus[1].metrics.temp_c, None);
    }

    #[test]
    fn processes_are_matched_to_their_gpu_and_summed_by_pid() {
        let gpus = parse_gpus("0, GPU-aa, A, 0, 1, 2, 3\n1, GPU-bb, B, 0, 1, 2, 3\n");
        let apps = parse_apps(
            "GPU-aa, 2594, 128\nGPU-bb, 2594, 128\nGPU-bb, 77, [N/A]\nGPU-zz, 5, 1\nbad\n",
            &gpus,
        );
        assert_eq!(
            apps,
            vec![
                GpuProcess {
                    gpu_index: 0,
                    pid: 2594,
                    mem_bytes: Some(128 * MIB)
                },
                GpuProcess {
                    gpu_index: 1,
                    pid: 2594,
                    mem_bytes: Some(128 * MIB)
                },
                GpuProcess {
                    gpu_index: 1,
                    pid: 77,
                    mem_bytes: None
                },
            ]
        );
        assert_eq!(memory_by_pid(&apps), HashMap::from([(2594, 256 * MIB)]));
    }
}
