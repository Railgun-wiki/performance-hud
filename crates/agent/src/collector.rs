use hud_protocol::{Cpu, Disk, Gpu, Memory, Network, Sample, VERSION};
use nvml_wrapper::{bitmasks::InitFlags, enum_wrappers::device::TemperatureSensor, Nvml};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

type Counters = BTreeMap<String, (u64, u64)>;
pub struct Collector {
    proc: PathBuf,
    sys: PathBuf,
    previous_cpu: Counters,
    previous_network: Counters,
    previous_disk: Counters,
    previous_time: Option<Instant>,
    nvml: Option<Nvml>,
    live_nvml: bool,
    nvml_retry_at: Option<Instant>,
}
impl Default for Collector {
    fn default() -> Self {
        Self::new()
    }
}
impl Collector {
    pub fn new() -> Self {
        let mut this = Self::from_roots("/proc".into(), "/sys".into());
        this.live_nvml = true;
        this
    }
    pub fn from_roots(proc: PathBuf, sys: PathBuf) -> Self {
        Self {
            proc,
            sys,
            previous_cpu: Counters::new(),
            previous_network: Counters::new(),
            previous_disk: Counters::new(),
            previous_time: None,
            nvml: None,
            live_nvml: false,
            nvml_retry_at: None,
        }
    }
    pub fn sample(&mut self, session_id: &str, sequence: u64) -> Sample {
        let now = Instant::now();
        let elapsed = self
            .previous_time
            .map(|t| now.duration_since(t).as_secs_f64());
        self.previous_time = Some(now);
        let current = parse_cpu(&read(self.proc.join("stat")));
        let usage = |id: &str| {
            current.get(id).and_then(|&new| {
                self.previous_cpu
                    .get(id)
                    .and_then(|&old| cpu_usage(old, new))
            })
        };
        let mut core_ids: Vec<_> = current.keys().filter(|id| id.as_str() != "cpu").collect();
        core_ids.sort_by_key(|id| {
            id.strip_prefix("cpu")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0)
        });
        let cpu = Cpu {
            usage_percent: usage("cpu"),
            cores: core_ids.into_iter().map(|id| usage(id)).collect(),
            temperature_c: self.cpu_temperature(),
        };
        self.previous_cpu = current;
        let memory = parse_memory(&read(self.proc.join("meminfo")));
        let hostname = read(self.proc.join("sys/kernel/hostname"))
            .trim()
            .to_owned();
        let networks = self.networks(elapsed);
        let disks = self.disks(elapsed);
        Sample {
            version: VERSION,
            session_id: session_id.into(),
            sequence,
            timestamp_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            hostname,
            cpu,
            memory,
            gpus: self.gpus(),
            networks,
            disks,
        }
    }
    fn cpu_temperature(&self) -> Option<f64> {
        for dir in entries(self.sys.join("class/hwmon")) {
            let name = read(dir.join("name"));
            if !matches!(
                name.trim(),
                "k10temp" | "coretemp" | "cpu_thermal" | "zenpower"
            ) {
                continue;
            }
            let mut fallback = None;
            for input in entries(&dir).into_iter().filter(|p| {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .ends_with("_input")
            }) {
                let stem = input.file_stem()?.to_str()?.strip_suffix("_input")?;
                if !stem.starts_with("temp") {
                    continue;
                }
                let value = number(&input).map(|v| v as f64 / 1000.0);
                if fallback.is_none() {
                    fallback = value;
                }
                let label = read(dir.join(format!("{stem}_label")));
                if label.contains("Tctl") || label.contains("Package") {
                    return value;
                }
            }
            if fallback.is_some() {
                return fallback;
            }
        }
        for dir in entries(self.sys.join("class/thermal")) {
            let kind = read(dir.join("type"));
            if kind.trim() == "cpu-thermal" || kind.trim() == "x86_pkg_temp" {
                return number(dir.join("temp")).map(|v| v as f64 / 1000.0);
            }
        }
        None
    }
    fn networks(&mut self, elapsed: Option<f64>) -> Vec<Network> {
        let default = default_interface(&read(self.proc.join("net/route")));
        let mut current = Counters::new();
        let mut out = Vec::new();
        for dir in entries(self.sys.join("class/net")) {
            let id = dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if id == "lo" {
                continue;
            }
            let rates = match (
                number(dir.join("statistics/rx_bytes")),
                number(dir.join("statistics/tx_bytes")),
            ) {
                (Some(rx), Some(tx)) => {
                    let new = (rx, tx);
                    let rate = rates(self.previous_network.get(&id).copied(), new, elapsed);
                    current.insert(id.clone(), new);
                    rate
                }
                _ => (None, None),
            };
            out.push(Network {
                is_default: default.as_deref() == Some(&id),
                id,
                rx_bytes_per_sec: rates.0,
                tx_bytes_per_sec: rates.1,
            });
        }
        self.previous_network = current;
        out
    }
    fn disks(&mut self, elapsed: Option<f64>) -> Vec<Disk> {
        let mut current = Counters::new();
        let mut out = Vec::new();
        for dir in entries(self.sys.join("block")) {
            // Whole hardware block devices only; avoid dm/md/partitions and memory-backed disks.
            if !dir.join("device").exists()
                || dir.join("partition").exists()
                || fs::canonicalize(&dir)
                    .ok()
                    .is_some_and(|p| p.to_string_lossy().contains("/virtual/"))
            {
                continue;
            }
            let id = dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let values: Vec<u64> = read(dir.join("stat"))
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            let rate = if values.len() >= 7 {
                match (values[2].checked_mul(512), values[6].checked_mul(512)) {
                    (Some(a), Some(b)) => {
                        let new = (a, b);
                        let rate = rates(self.previous_disk.get(&id).copied(), new, elapsed);
                        current.insert(id.clone(), new);
                        rate
                    }
                    _ => (None, None),
                }
            } else {
                (None, None)
            };
            out.push(Disk {
                id,
                read_bytes_per_sec: rate.0,
                write_bytes_per_sec: rate.1,
            });
        }
        self.previous_disk = current;
        out
    }
    fn ensure_nvml(&mut self) {
        if !self.live_nvml
            || self.nvml.is_some()
            || self.nvml_retry_at.is_some_and(|at| Instant::now() < at)
        {
            return;
        }
        // Called only after the NVIDIA device's runtime power check. NO_ATTACH
        // prevents PCI handle discovery on tested drivers (NVML_ERROR_NOT_FOUND).
        match Nvml::init_with_flags(InitFlags::NO_GPUS) {
            Ok(nvml) => {
                self.nvml = Some(nvml);
                self.nvml_retry_at = None;
            }
            Err(error) => {
                eprintln!("NVIDIA metric initialization unavailable: {error}");
                self.nvml_retry_at = Some(Instant::now() + Duration::from_secs(30));
            }
        }
    }
    fn gpus(&mut self) -> Vec<Gpu> {
        let mut out = BTreeMap::new();
        for card in entries(self.sys.join("class/drm")) {
            let name = card.file_name().unwrap_or_default().to_string_lossy();
            if !name
                .strip_prefix("card")
                .is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            {
                continue;
            }
            let device = card.join("device");
            let uevent = read(device.join("uevent"));
            let Some(id) = uevent
                .lines()
                .find_map(|s| s.strip_prefix("PCI_SLOT_NAME="))
                .map(str::to_owned)
            else {
                continue;
            };
            let vendor = match read(device.join("vendor")).trim() {
                "0x10de" => "nvidia",
                "0x1002" => "amd",
                "0x8086" => "intel",
                _ => "unknown",
            };
            let power = read(device.join("power/runtime_status"));
            let suspended = matches!(power.trim(), "suspended" | "suspending");
            let mut gpu = Gpu {
                id: id.clone(),
                name: format!("{} GPU ({id})", vendor.to_uppercase()),
                vendor: vendor.into(),
                state: if suspended {
                    "suspended"
                } else {
                    "unavailable"
                }
                .into(),
                usage_percent: None,
                memory_used_bytes: None,
                memory_total_bytes: None,
                temperature_c: None,
            };
            let product = read(device.join("product_name")).trim().to_string();
            if !product.is_empty() {
                gpu.name = product;
            }
            if !suspended {
                match vendor {
                    "amd" => {
                        gpu.usage_percent = number(device.join("gpu_busy_percent"))
                            .map(|v| (v as f64).clamp(0.0, 100.0));
                        gpu.memory_used_bytes = number(device.join("mem_info_vram_used"));
                        gpu.memory_total_bytes = number(device.join("mem_info_vram_total"));
                        gpu.temperature_c = entries(device.join("hwmon"))
                            .iter()
                            .find_map(|h| number(h.join("temp1_input")))
                            .map(|v| v as f64 / 1000.0);
                        if gpu.usage_percent.is_some() {
                            gpu.state = "active".into();
                        }
                    }
                    "nvidia" => {
                        self.ensure_nvml();
                        if let Some(device) = self
                            .nvml
                            .as_ref()
                            .and_then(|n| n.device_by_pci_bus_id(id.as_str()).ok())
                        {
                            if let Ok(name) = device.name() {
                                gpu.name = name;
                            }
                            gpu.usage_percent =
                                device.utilization_rates().ok().map(|v| v.gpu as f64);
                            if let Ok(memory) = device.memory_info() {
                                gpu.memory_used_bytes = Some(memory.used);
                                gpu.memory_total_bytes = Some(memory.total);
                            }
                            gpu.temperature_c = device
                                .temperature(TemperatureSensor::Gpu)
                                .ok()
                                .map(|v| v as f64);
                            if gpu.usage_percent.is_some() {
                                gpu.state = "active".into();
                            }
                        }
                    }
                    _ => {}
                }
            }
            out.insert(id, gpu);
        }
        out.into_values().collect()
    }
}
fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap_or_default()
}
fn number(path: impl AsRef<Path>) -> Option<u64> {
    read(path).trim().parse().ok()
}
fn entries(path: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths
}
pub fn parse_cpu(text: &str) -> Counters {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let id = parts.next()?;
            if id != "cpu"
                && !id
                    .strip_prefix("cpu")
                    .is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            {
                return None;
            }
            let values: Vec<u64> = parts
                .take(8)
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            if values.len() < 4 {
                return None;
            }
            let total = values.iter().try_fold(0u64, |a, b| a.checked_add(*b))?;
            let idle = values[3].checked_add(*values.get(4).unwrap_or(&0))?;
            Some((id.to_string(), (total, idle)))
        })
        .collect()
}
pub fn cpu_usage(old: (u64, u64), new: (u64, u64)) -> Option<f64> {
    let total = new.0.checked_sub(old.0)?;
    let idle = new.1.checked_sub(old.1)?;
    if total == 0 || idle > total {
        return None;
    }
    Some(100.0 * (total - idle) as f64 / total as f64)
}
pub fn rates(
    old: Option<(u64, u64)>,
    new: (u64, u64),
    seconds: Option<f64>,
) -> (Option<f64>, Option<f64>) {
    let (Some(old), Some(seconds)) = (old, seconds) else {
        return (None, None);
    };
    if !seconds.is_finite() || seconds <= 0.0 {
        return (None, None);
    }
    // A reset in either counter invalidates the whole pair for this sampling interval.
    let (Some(a), Some(b)) = (new.0.checked_sub(old.0), new.1.checked_sub(old.1)) else {
        return (None, None);
    };
    (Some(a as f64 / seconds), Some(b as f64 / seconds))
}
pub fn parse_memory(text: &str) -> Memory {
    let values: BTreeMap<_, _> = text
        .lines()
        .filter_map(|s| {
            let mut p = s.split_whitespace();
            Some((p.next()?, p.next()?.parse::<u64>().ok()?.checked_mul(1024)?))
        })
        .collect();
    let total = values.get("MemTotal:").copied();
    let available = values.get("MemAvailable:").copied();
    Memory {
        total_bytes: total,
        used_bytes: total.zip(available).and_then(|(t, a)| t.checked_sub(a)),
    }
}
pub fn default_interface(text: &str) -> Option<String> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let p: Vec<_> = line.split_whitespace().collect();
            if p.len() < 8 || p[1] != "00000000" || u32::from_str_radix(p[3], 16).ok()? & 1 == 0 {
                return None;
            }
            Some((p[6].parse::<u32>().ok()?, p[0].to_string()))
        })
        .min_by_key(|p| p.0)
        .map(|p| p.1)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn write(root: &Path, name: &str, value: &str) {
        let p = root.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, value).unwrap();
    }
    #[test]
    fn cpu_guest_not_double_counted() {
        let p = parse_cpu("cpu 10 0 10 80 0 0 0 0 10 0\ncpu0 10 0 10 80\nintr 99");
        assert_eq!(p["cpu"], (100, 80));
        assert_eq!(cpu_usage((100, 80), (200, 130)), Some(50.0));
        assert_eq!(cpu_usage((200, 130), (100, 80)), None);
    }
    #[test]
    fn rates_use_actual_time_and_reset() {
        assert_eq!(
            rates(Some((100, 200)), (200, 400), Some(2.0)),
            (Some(50.0), Some(100.0))
        );
        assert_eq!(rates(Some((100, 200)), (0, 400), Some(1.0)), (None, None));
        assert_eq!(rates(None, (200, 400), Some(1.0)), (None, None));
    }
    #[test]
    fn memory_available_definition() {
        let m = parse_memory("MemTotal: 1000 kB\nMemAvailable: 400 kB\nMemFree: 10 kB");
        assert_eq!(m.used_bytes, Some(600 * 1024));
        assert_eq!(parse_memory("").used_bytes, None);
    }
    #[test]
    fn default_route_uses_lowest_metric() {
        assert_eq!(default_interface("header\neth0 00000000 00000001 0003 0 0 100 00000000\nwlan0 00000000 00000001 0003 0 0 50 00000000"),Some("wlan0".into()));
    }
    #[test]
    fn device_reappearance_restarts_baseline() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let sys = root.join("sys");
        let proc = root.join("proc");
        write(&sys, "class/net/eth0/statistics/rx_bytes", "100");
        write(&sys, "class/net/eth0/statistics/tx_bytes", "200");
        let mut c = Collector::from_roots(proc, sys.clone());
        assert_eq!(c.networks(Some(1.0))[0].rx_bytes_per_sec, None);
        write(&sys, "class/net/eth0/statistics/rx_bytes", "200");
        assert_eq!(c.networks(Some(1.0))[0].rx_bytes_per_sec, Some(100.0));
        fs::remove_dir_all(sys.join("class/net/eth0")).unwrap();
        assert!(c.networks(Some(1.0)).is_empty());
        write(&sys, "class/net/eth0/statistics/rx_bytes", "400");
        write(&sys, "class/net/eth0/statistics/tx_bytes", "400");
        assert_eq!(c.networks(Some(1.0))[0].rx_bytes_per_sec, None);
    }
    #[test]
    fn gpu_identity_suspend_and_missing_driver() {
        let tmp = tempfile::tempdir().unwrap();
        let sys = tmp.path().join("sys");
        write(
            &sys,
            "class/drm/card0/device/uevent",
            "PCI_SLOT_NAME=0000:07:00.0",
        );
        write(&sys, "class/drm/card0/device/vendor", "0x1002");
        write(&sys, "class/drm/card0/device/gpu_busy_percent", "12");
        write(
            &sys,
            "class/drm/card1/device/uevent",
            "PCI_SLOT_NAME=0000:01:00.0",
        );
        write(&sys, "class/drm/card1/device/vendor", "0x10de");
        let mut c = Collector::from_roots(tmp.path().join("proc"), sys.clone());
        let g = c.gpus();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].state, "unavailable");
        assert_eq!(g[1].usage_percent, Some(12.0));
        write(
            &sys,
            "class/drm/card0/device/power/runtime_status",
            "suspended",
        );
        let g = c.gpus();
        assert_eq!(g[1].state, "suspended");
        assert_eq!(g[1].usage_percent, None);
        write(
            &sys,
            "class/drm/card1/device/power/runtime_status",
            "suspended",
        );
        c.live_nvml = true;
        let g = c.gpus();
        assert_eq!(g[0].state, "suspended");
        assert_eq!(g[0].usage_percent, None);
        assert!(c.nvml.is_none());
        assert!(
            c.nvml_retry_at.is_none(),
            "suspended GPU must not initialize NVML"
        );
    }
    #[test]
    fn partitions_and_virtual_disks_excluded() {
        let tmp = tempfile::tempdir().unwrap();
        let sys = tmp.path().join("sys");
        write(&sys, "block/nvme0n1/device/name", "disk");
        write(&sys, "block/nvme0n1/stat", "0 0 100 0 0 0 200 0 0 0 0");
        write(&sys, "block/nvme0n1p1/device/name", "disk");
        write(&sys, "block/nvme0n1p1/partition", "1");
        write(&sys, "block/loop0/stat", "0 0 100 0 0 0 200");
        let mut c = Collector::from_roots(tmp.path().join("proc"), sys);
        assert_eq!(c.disks(Some(1.0)).len(), 1);
    }
    #[test]
    fn missing_everything_is_safe() {
        let tmp = tempfile::tempdir().unwrap();
        let mut c = Collector::from_roots(tmp.path().join("proc"), tmp.path().join("sys"));
        let s = c.sample("test", 0);
        assert!(s.gpus.is_empty());
        assert_eq!(s.cpu.usage_percent, None);
        assert_eq!(s.memory.total_bytes, None);
    }
}
