use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, FILETIME, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows_sys::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::fps::FpsMonitor;

type PdhHandle = isize;

const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const IF_TYPE_TUNNEL: u32 = 131;
pub const HISTORY_CAP: usize = 60;

#[derive(Clone, Copy, Default)]
pub struct TopProcess {
    pub name: [u8; 24],
    pub len: u8,
    pub ram_mb: f32,
}

impl TopProcess {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.name[..self.len as usize]).unwrap_or("")
    }
}

#[derive(Clone, Copy, Default)]
pub struct Snapshot {
    pub cpu_pct: f32,
    pub cpu_ghz: f32,
    pub cpu_threads: u32,
    pub ram_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub gpu_pct: f32,
    pub vram_ded_mb: f32,
    pub vram_shared_mb: f32,
    pub disk_pct: f32,
    pub disk_read_mbs: f32,
    pub disk_write_mbs: f32,
    pub net_down_kbs: f32,
    pub net_up_kbs: f32,
    pub net_pct: f32,
    pub fps: f32,
    pub frametime_ms: f32,
    pub fps_pct: f32,
    pub self_ram_mb: f32,
    pub top_procs: [TopProcess; 3],
}

#[derive(Clone, Copy)]
pub struct RingSeries {
    buf: [f32; HISTORY_CAP],
    head: usize,
    len: usize,
}

impl Default for RingSeries {
    fn default() -> Self {
        Self {
            buf: [0.0; HISTORY_CAP],
            head: 0,
            len: 0,
        }
    }
}

impl RingSeries {
    pub fn push(&mut self, val: f32) {
        self.buf[self.head] = val.clamp(0.0, 100.0);
        self.head = (self.head + 1) % HISTORY_CAP;
        if self.len < HISTORY_CAP {
            self.len += 1;
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn get(&self, idx: usize) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let start = if self.len < HISTORY_CAP {
            0
        } else {
            self.head
        };
        let pos = (start + idx.min(self.len - 1)) % HISTORY_CAP;
        self.buf[pos]
    }
}

#[derive(Default)]
pub struct History {
    pub cpu: RingSeries,
    pub gpu: RingSeries,
    pub ram: RingSeries,
    pub fps: RingSeries,
    pub disk: RingSeries,
    pub net: RingSeries,
    pub io_combined: RingSeries,
}

impl History {
    pub fn push_snapshot(&mut self, s: &Snapshot) {
        self.cpu.push(s.cpu_pct);
        self.gpu.push(s.gpu_pct);
        self.ram.push(s.ram_pct);
        self.fps.push(s.fps_pct);
        self.disk.push(s.disk_pct);
        self.net.push(s.net_pct);
        self.io_combined.push((s.disk_pct.max(s.net_pct)).clamp(0.0, 100.0));
    }
}

fn wide_literal(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

struct PdhQuery {
    handle: PdhHandle,
}

impl PdhQuery {
    fn open() -> Option<Self> {
        let mut handle: PdhHandle = 0;
        let status = unsafe { PdhOpenQueryW(null(), 0, &mut handle) };
        if status == ERROR_SUCCESS {
            Some(Self { handle })
        } else {
            None
        }
    }

    fn add_counter(&self, path: &[u16]) -> Option<PdhHandle> {
        let mut counter: PdhHandle = 0;
        let status = unsafe { PdhAddEnglishCounterW(self.handle, path.as_ptr(), 0, &mut counter) };
        if status == ERROR_SUCCESS {
            Some(counter)
        } else {
            None
        }
    }

    fn collect(&self) -> bool {
        unsafe { PdhCollectQueryData(self.handle) == ERROR_SUCCESS }
    }
}

impl Drop for PdhQuery {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                PdhCloseQuery(self.handle);
            }
        }
    }
}

pub struct Collector {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    cpu_threads: u32,

    prev_net_in: u64,
    prev_net_out: u64,
    prev_net_time: Instant,
    net_peak_kbs: f32,
    fps_mon: FpsMonitor,
    fps_peak: f32,

    static_query: Option<PdhQuery>,
    cpu_perf_counter: Option<PdhHandle>,
    cpu_freq_counter: Option<PdhHandle>,
    disk_time_counter: Option<PdhHandle>,
    disk_read_counter: Option<PdhHandle>,
    disk_write_counter: Option<PdhHandle>,
    gpu_ded_mem_counter: Option<PdhHandle>,
    gpu_shared_mem_counter: Option<PdhHandle>,

    gpu_engine_query: Option<PdhQuery>,
    gpu_engine_counter: Option<PdhHandle>,
    pending_gpu_query: Option<PdhQuery>,
    pending_gpu_counter: Option<PdhHandle>,
    gpu_refresh_ticks: u32,
    gpu_engine_path: Vec<u16>,

    pdh_buf: Vec<u64>,
    luid_mem: Vec<(u64, f64, f64)>,
    engines: Vec<(u64, u32, f64)>,
}

impl Collector {
    pub fn new() -> Self {
        let mut sys_info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        unsafe { GetSystemInfo(&mut sys_info) };

        let (idle, kernel, user) = read_system_times();
        let (net_in, net_out) = read_network_totals();

        let cpu_perf_path = wide_literal(r"\Processor Information(_Total)\% Processor Performance");
        let cpu_freq_path = wide_literal(r"\Processor Information(_Total)\Processor Frequency");
        let disk_time_path = wide_literal(r"\PhysicalDisk(_Total)\% Disk Time");
        let disk_read_path = wide_literal(r"\PhysicalDisk(_Total)\Disk Read Bytes/sec");
        let disk_write_path = wide_literal(r"\PhysicalDisk(_Total)\Disk Write Bytes/sec");
        let gpu_ded_path = wide_literal(r"\GPU Adapter Memory(*)\Dedicated Usage");
        let gpu_shared_path = wide_literal(r"\GPU Adapter Memory(*)\Shared Usage");
        let gpu_engine_path = wide_literal(r"\GPU Engine(*)\Utilization Percentage");

        let static_query = PdhQuery::open();
        let (
            cpu_perf_counter,
            cpu_freq_counter,
            disk_time_counter,
            disk_read_counter,
            disk_write_counter,
            gpu_ded_mem_counter,
            gpu_shared_mem_counter,
        ) = if let Some(ref q) = static_query {
            let cp = q.add_counter(&cpu_perf_path);
            let cf = q.add_counter(&cpu_freq_path);
            let dt = q.add_counter(&disk_time_path);
            let dr = q.add_counter(&disk_read_path);
            let dw = q.add_counter(&disk_write_path);
            let gd = q.add_counter(&gpu_ded_path);
            let gs = q.add_counter(&gpu_shared_path);
            q.collect();
            (cp, cf, dt, dr, dw, gd, gs)
        } else {
            (None, None, None, None, None, None, None)
        };

        let gpu_engine_query = PdhQuery::open();
        let gpu_engine_counter = if let Some(ref q) = gpu_engine_query {
            let c = q.add_counter(&gpu_engine_path);
            q.collect();
            c
        } else {
            None
        };

        Self {
            prev_idle: idle,
            prev_kernel: kernel,
            prev_user: user,
            cpu_threads: sys_info.dwNumberOfProcessors.max(1),
            prev_net_in: net_in,
            prev_net_out: net_out,
            prev_net_time: Instant::now(),
            net_peak_kbs: 1024.0,
            fps_mon: FpsMonitor::start(),
            fps_peak: 120.0,
            static_query,
            cpu_perf_counter,
            cpu_freq_counter,
            disk_time_counter,
            disk_read_counter,
            disk_write_counter,
            gpu_ded_mem_counter,
            gpu_shared_mem_counter,
            gpu_engine_query,
            gpu_engine_counter,
            pending_gpu_query: None,
            pending_gpu_counter: None,
            gpu_refresh_ticks: 0,
            gpu_engine_path,
            pdh_buf: Vec::with_capacity(2048),
            luid_mem: Vec::with_capacity(8),
            engines: Vec::with_capacity(32),
        }
    }

    pub fn sample(&mut self, collect_top_procs: bool) -> Snapshot {
        let mut snap = Snapshot {
            cpu_threads: self.cpu_threads,
            ..Default::default()
        };

        // 1. CPU %
        let (idle, kernel, user) = read_system_times();
        let d_idle = idle.saturating_sub(self.prev_idle);
        let d_kernel = kernel.saturating_sub(self.prev_kernel);
        let d_user = user.saturating_sub(self.prev_user);
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;
        let total_cpu = d_kernel.saturating_add(d_user);
        if total_cpu > 0 {
            let busy = total_cpu.saturating_sub(d_idle);
            snap.cpu_pct = ((busy as f64 / total_cpu as f64) * 100.0).clamp(0.0, 100.0) as f32;
        }

        // 2. RAM
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
            let total = mem.ullTotalPhys as f64;
            let avail = mem.ullAvailPhys as f64;
            let used = (total - avail).max(0.0);
            const GB: f64 = 1024.0 * 1024.0 * 1024.0;
            snap.ram_total_gb = (total / GB) as f32;
            snap.ram_used_gb = (used / GB) as f32;
            if total > 0.0 {
                snap.ram_pct = ((used / total) * 100.0).clamp(0.0, 100.0) as f32;
            }
        }

        // 3. Network
        let now = Instant::now();
        let dt = now.duration_since(self.prev_net_time).as_secs_f64();
        let (net_in, net_out) = read_network_totals();
        if dt > 0.05 {
            let d_in = net_in.saturating_sub(self.prev_net_in);
            let d_out = net_out.saturating_sub(self.prev_net_out);
            snap.net_down_kbs = ((d_in as f64 / 1024.0) / dt) as f32;
            snap.net_up_kbs = ((d_out as f64 / 1024.0) / dt) as f32;
        }
        self.prev_net_in = net_in;
        self.prev_net_out = net_out;
        self.prev_net_time = now;

        let net_total_kbs = snap.net_down_kbs + snap.net_up_kbs;
        if net_total_kbs > self.net_peak_kbs {
            self.net_peak_kbs = net_total_kbs;
        } else {
            self.net_peak_kbs = (self.net_peak_kbs * 0.992).max(1024.0);
        }
        snap.net_pct = ((net_total_kbs / self.net_peak_kbs) * 100.0).clamp(0.0, 100.0);

        // 4. Static PDH: CPU GHz, Disk, GPU Memory
        self.luid_mem.clear();
        if let Some(ref q) = self.static_query {
            if q.collect() {
                let base_mhz = self.cpu_freq_counter.map_or(0.0, read_pdh_scalar);
                let perf_pct = self.cpu_perf_counter.map_or(0.0, read_pdh_scalar);
                if base_mhz > 0.0 {
                    let mhz = if perf_pct > 0.0 {
                        base_mhz * (perf_pct / 100.0)
                    } else {
                        base_mhz
                    };
                    snap.cpu_ghz = (mhz / 1000.0).clamp(0.1, 10.0) as f32;
                }

                if let Some(c) = self.disk_time_counter {
                    snap.disk_pct = read_pdh_scalar(c).clamp(0.0, 100.0) as f32;
                }
                if let Some(c) = self.disk_read_counter {
                    snap.disk_read_mbs = (read_pdh_scalar(c) / (1024.0 * 1024.0)).max(0.0) as f32;
                }
                if let Some(c) = self.disk_write_counter {
                    snap.disk_write_mbs = (read_pdh_scalar(c) / (1024.0 * 1024.0)).max(0.0) as f32;
                }
                if let Some(c) = self.gpu_ded_mem_counter {
                    read_pdh_array(c, &mut self.pdh_buf, |name, val| {
                        if let Some(luid) = parse_luid_from_wide(name) {
                            upsert_luid_mem(&mut self.luid_mem, luid, val, true);
                        }
                    });
                }
                if let Some(c) = self.gpu_shared_mem_counter {
                    read_pdh_array(c, &mut self.pdh_buf, |name, val| {
                        if let Some(luid) = parse_luid_from_wide(name) {
                            upsert_luid_mem(&mut self.luid_mem, luid, val, false);
                        }
                    });
                }
            }
        }

        let primary_luid = self
            .luid_mem
            .iter()
            .max_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
            })
            .copied();

        if let Some((_, ded, shared)) = primary_luid {
            const MB: f64 = 1024.0 * 1024.0;
            snap.vram_ded_mb = (ded / MB).max(0.0) as f32;
            snap.vram_shared_mb = (shared / MB).max(0.0) as f32;
        }

        // 5. GPU Engine PDH (staggered refresh to pick up newly opened apps/games)
        self.gpu_refresh_ticks += 1;
        if self.gpu_refresh_ticks == 16 {
            if let Some(pq) = PdhQuery::open() {
                if let Some(pc) = pq.add_counter(&self.gpu_engine_path) {
                    if pq.collect() {
                        self.pending_gpu_query = Some(pq);
                        self.pending_gpu_counter = Some(pc);
                    }
                }
            }
        } else if self.gpu_refresh_ticks >= 17 {
            self.gpu_refresh_ticks = 0;
            if let (Some(pq), Some(pc)) = (
                self.pending_gpu_query.take(),
                self.pending_gpu_counter.take(),
            ) {
                self.gpu_engine_query = Some(pq);
                self.gpu_engine_counter = Some(pc);
            }
        }

        self.engines.clear();
        if let (Some(q), Some(c)) = (&self.gpu_engine_query, self.gpu_engine_counter) {
            if q.collect() {
                read_pdh_array(c, &mut self.pdh_buf, |name, val| {
                    if val <= 0.0001 {
                        return;
                    }
                    if let (Some(luid), Some(eng)) =
                        (parse_luid_from_wide(name), parse_eng_from_wide(name))
                    {
                        if let Some(entry) = self
                            .engines
                            .iter_mut()
                            .find(|e| e.0 == luid && e.1 == eng)
                        {
                            entry.2 += val;
                        } else {
                            self.engines.push((luid, eng, val));
                        }
                    }
                });
            }
        }

        let target_luid = primary_luid.map(|(l, _, _)| l);
        let max_gpu = self
            .engines
            .iter()
            .filter(|e| target_luid.map_or(true, |l| e.0 == l))
            .map(|e| e.2)
            .fold(0.0f64, f64::max);
        snap.gpu_pct = max_gpu.clamp(0.0, 100.0) as f32;
        let (fps, ms) = self.fps_mon.read();
        snap.fps = fps;
        snap.frametime_ms = ms;
        if fps > self.fps_peak {
            self.fps_peak = fps;
        } else {
            self.fps_peak = (self.fps_peak * 0.995).max(120.0);
        }
        snap.fps_pct = if fps > 0.0 {
            ((fps / self.fps_peak) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        if collect_top_procs {
            snap.top_procs = read_top_ram_processes();
        }
        snap.self_ram_mb = read_self_private_mb();

        snap
    }
}

fn read_top_ram_processes() -> [TopProcess; 3] {
    let mut top = [TopProcess::default(); 3];
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
        return top;
    }

    let mut pe: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

    if unsafe { Process32FirstW(snapshot, &mut pe) } != 0 {
        loop {
            let pid = pe.th32ProcessID;
            if pid > 4 {
                let hproc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
                if !hproc.is_null() {
                    let mut pmc: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
                    pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                    let ok = unsafe {
                        GetProcessMemoryInfo(
                            hproc,
                            &mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX as *mut _,
                            pmc.cb,
                        )
                    };
                    unsafe { CloseHandle(hproc) };

                    if ok != 0 {
                        let bytes = if pmc.PrivateUsage > 0 {
                            pmc.PrivateUsage
                        } else {
                            pmc.WorkingSetSize
                        };
                        let mb = (bytes as f64 / (1024.0 * 1024.0)) as f32;
                        if mb > top[2].ram_mb {
                            let mut entry = TopProcess {
                                name: [0u8; 24],
                                len: 0,
                                ram_mb: mb,
                            };
                            encode_exe_short(&pe.szExeFile, &mut entry);
                            insert_top3(&mut top, entry);
                        }
                    }
                }
            }
            if unsafe { Process32NextW(snapshot, &mut pe) } == 0 {
                break;
            }
        }
    }

    unsafe { CloseHandle(snapshot) };
    top
}

fn encode_exe_short(wide_name: &[u16], out: &mut TopProcess) {
    let end = wide_name
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(wide_name.len());
    let mut len = 0usize;
    for &wc in &wide_name[..end] {
        if len >= out.name.len() {
            break;
        }
        let b = if wc <= 0x7F { wc as u8 } else { b'?' };
        out.name[len] = b;
        len += 1;
    }
    if len >= 4
        && out.name[len - 4..len].eq_ignore_ascii_case(b".exe")
    {
        len -= 4;
    }
    out.len = len as u8;
}

fn insert_top3(top: &mut [TopProcess; 3], item: TopProcess) {
    if item.ram_mb > top[0].ram_mb {
        top[2] = top[1];
        top[1] = top[0];
        top[0] = item;
    } else if item.ram_mb > top[1].ram_mb {
        top[2] = top[1];
        top[1] = item;
    } else if item.ram_mb > top[2].ram_mb {
        top[2] = item;
    }
}

fn read_self_private_mb() -> f32 {
    let mut pmc: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX as *mut _,
            pmc.cb,
        )
    };
    if ok != 0 {
        (pmc.PrivateUsage as f64 / (1024.0 * 1024.0)) as f32
    } else {
        0.0
    }
}

fn read_system_times() -> (u64, u64, u64) {
    let mut idle: FILETIME = unsafe { std::mem::zeroed() };
    let mut kernel: FILETIME = unsafe { std::mem::zeroed() };
    let mut user: FILETIME = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    if ok != 0 {
        (
            filetime_to_u64(idle),
            filetime_to_u64(kernel),
            filetime_to_u64(user),
        )
    } else {
        (0, 0, 0)
    }
}

fn read_network_totals() -> (u64, u64) {
    let mut table: *mut MIB_IF_TABLE2 = null_mut();
    let status = unsafe { GetIfTable2(&mut table) };
    if status != 0 || table.is_null() {
        return (0, 0);
    }

    let mut hw_in = 0u64;
    let mut hw_out = 0u64;
    let mut fallback_in = 0u64;
    let mut fallback_out = 0u64;

    unsafe {
        let count = (*table).NumEntries as usize;
        let rows_ptr: *const MIB_IF_ROW2 = (*table).Table.as_ptr();
        let rows = std::slice::from_raw_parts(rows_ptr, count);
        for row in rows {
            if row.OperStatus != IfOperStatusUp
                || row.Type == IF_TYPE_SOFTWARE_LOOPBACK
                || row.Type == IF_TYPE_TUNNEL
            {
                continue;
            }
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            let is_hardware = (flags & 0x01) != 0;
            let is_filter = (flags & 0x02) != 0;
            if is_filter {
                continue;
            }
            if is_hardware {
                hw_in = hw_in.saturating_add(row.InOctets);
                hw_out = hw_out.saturating_add(row.OutOctets);
            } else {
                fallback_in = fallback_in.saturating_add(row.InOctets);
                fallback_out = fallback_out.saturating_add(row.OutOctets);
            }
        }
        FreeMibTable(table as *const c_void);
    }

    if hw_in > 0 || hw_out > 0 {
        (hw_in, hw_out)
    } else {
        (fallback_in, fallback_out)
    }
}

fn read_pdh_scalar(counter: PdhHandle) -> f64 {
    let mut val: PDH_FMT_COUNTERVALUE = unsafe { std::mem::zeroed() };
    let status = unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, null_mut(), &mut val) };
    if status == ERROR_SUCCESS {
        unsafe { val.Anonymous.doubleValue }
    } else {
        0.0
    }
}

fn read_pdh_array<F>(counter: PdhHandle, buf: &mut Vec<u64>, mut on_item: F)
where
    F: FnMut(&[u16], f64),
{
    let mut buf_size: u32 = 0;
    let mut item_count: u32 = 0;
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            null_mut(),
        )
    };
    if status != PDH_MORE_DATA && status != ERROR_SUCCESS {
        return;
    }
    if buf_size == 0 {
        return;
    }
    let needed_u64 = (buf_size as usize + 7) / 8;
    if buf.len() < needed_u64 {
        buf.resize(needed_u64, 0);
    }

    let mut actual_size = (buf.len() * 8) as u32;
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut actual_size,
            &mut item_count,
            buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W,
        )
    };
    if status != ERROR_SUCCESS || item_count == 0 {
        return;
    }

    let items = unsafe {
        std::slice::from_raw_parts(
            buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
            item_count as usize,
        )
    };
    for item in items {
        if item.szName.is_null() {
            continue;
        }
        let mut len = 0usize;
        unsafe {
            while *item.szName.add(len) != 0 && len < 260 {
                len += 1;
            }
            let name = std::slice::from_raw_parts(item.szName, len);
            let val = item.FmtValue.Anonymous.doubleValue;
            on_item(name, val);
        }
    }
}

fn upsert_luid_mem(vec: &mut Vec<(u64, f64, f64)>, luid: u64, val: f64, is_dedicated: bool) {
    if let Some(entry) = vec.iter_mut().find(|e| e.0 == luid) {
        if is_dedicated {
            entry.1 = val;
        } else {
            entry.2 = val;
        }
    } else if is_dedicated {
        vec.push((luid, val, 0.0));
    } else {
        vec.push((luid, 0.0, val));
    }
}

fn find_ascii_subslice(haystack: &[u16], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    'outer: for i in 0..=haystack.len() - needle.len() {
        for j in 0..needle.len() {
            let c = haystack[i + j];
            if c > 0x7F {
                continue 'outer;
            }
            let b = (c as u8).to_ascii_lowercase();
            if b != needle[j] {
                continue 'outer;
            }
        }
        return Some(i);
    }
    None
}

fn parse_hex_u32(slice: &[u16]) -> Option<(u32, usize)> {
    let mut i = 0usize;
    if slice.len() >= 2 && slice[0] == b'0' as u16 && (slice[1] == b'x' as u16 || slice[1] == b'X' as u16) {
        i = 2;
    }
    let start = i;
    let mut val = 0u32;
    while i < slice.len() {
        let c = slice[i];
        let d = match c {
            0x30..=0x39 => (c - 0x30) as u32,
            0x61..=0x66 => (c - 0x61 + 10) as u32,
            0x41..=0x46 => (c - 0x41 + 10) as u32,
            _ => break,
        };
        val = val.wrapping_shl(4) | d;
        i += 1;
    }
    if i > start {
        Some((val, i))
    } else {
        None
    }
}

fn parse_dec_u32(slice: &[u16]) -> Option<u32> {
    let mut i = 0usize;
    let mut val = 0u32;
    while i < slice.len() {
        let c = slice[i];
        if (0x30..=0x39).contains(&c) {
            val = val.saturating_mul(10).saturating_add((c - 0x30) as u32);
            i += 1;
        } else {
            break;
        }
    }
    if i > 0 { Some(val) } else { None }
}

fn parse_luid_from_wide(name: &[u16]) -> Option<u64> {
    let idx = find_ascii_subslice(name, b"luid_")?;
    let rest = &name[idx + 5..];
    let (hi, used) = parse_hex_u32(rest)?;
    let after = rest.get(used..)?;
    if after.first().copied() != Some(b'_' as u16) {
        return None;
    }
    let (lo, _) = parse_hex_u32(&after[1..])?;
    Some(((hi as u64) << 32) | (lo as u64))
}

fn parse_eng_from_wide(name: &[u16]) -> Option<u32> {
    let idx = find_ascii_subslice(name, b"_eng_")?;
    parse_dec_u32(&name[idx + 5..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pdh_gpu_instance_name() {
        let wide: Vec<u16> = "pid_12572_luid_0x00000000_0x000125c5_phys_0_eng_3_engtype_3D"
            .encode_utf16()
            .collect();
        assert_eq!(parse_luid_from_wide(&wide), Some(0x0001_25c5));
        assert_eq!(parse_eng_from_wide(&wide), Some(3));
    }

    #[test]
    fn collector_samples_valid_metrics() {
        let mut c = Collector::new();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let s = c.sample(true);
        assert!(s.cpu_threads >= 1);
        assert!((0.0..=100.0).contains(&s.cpu_pct));
        assert!(s.ram_total_gb > 0.0);
        assert!((0.0..=100.0).contains(&s.ram_pct));
        assert!((0.0..=100.0).contains(&s.gpu_pct));
        assert!(s.disk_read_mbs >= 0.0 && s.disk_write_mbs >= 0.0);
        assert!(s.net_down_kbs >= 0.0 && s.net_up_kbs >= 0.0);
        assert!(s.top_procs[0].ram_mb > 0.0 && !s.top_procs[0].as_str().is_empty());

        // Repeated top-process + PDH sampling should not leak private RAM
        let baseline = s.self_ram_mb;
        let mut last = s;
        for _ in 0..20 {
            last = c.sample(true);
        }
        assert!(last.self_ram_mb - baseline < 2.0);
    }
}
