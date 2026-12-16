use std::ptr::null;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, EnableTraceEx2,
    EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP,
    EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, OpenTraceW,
    PROCESSTRACE_HANDLE, PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME,
    ProcessTrace, StartTraceW, WNODE_FLAG_TRACED_GUID,
};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows_sys::core::GUID;

// Microsoft-Windows-DXGI: {CA11C036-0102-4A2D-A6AD-F03CFED5D3C9}
const DXGI_PROVIDER: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
// Microsoft-Windows-D3D9: {783ACA0A-790E-4D7F-8451-AA850511C6B9}
const D3D9_PROVIDER: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);

const DXGI_PRESENT_START_ID: u16 = 42;
const D3D9_PRESENT_START_ID: u16 = 1;
const SESSION_NAME: &str = "FerroMonitorFpsTrace";
const MAX_SLOTS: usize = 16;
const RING_CAP: usize = 256;

#[repr(C)]
struct TracePropsBuf {
    props: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

#[derive(Clone, Copy)]
struct PidSlot {
    pid: u32,
    qpc: [i64; RING_CAP],
    head: usize,
    len: usize,
    last_qpc: i64,
}

impl Default for PidSlot {
    fn default() -> Self {
        Self {
            pid: 0,
            qpc: [0; RING_CAP],
            head: 0,
            len: 0,
            last_qpc: 0,
        }
    }
}

impl PidSlot {
    fn push(&mut self, ts: i64) {
        self.qpc[self.head] = ts;
        self.head = (self.head + 1) % RING_CAP;
        if self.len < RING_CAP {
            self.len += 1;
        }
        self.last_qpc = ts;
    }

    fn compute_fps(&self, now_qpc: i64, qpc_freq: i64) -> Option<(f32, f32)> {
        if self.pid == 0 || self.len < 2 || qpc_freq <= 0 {
            return None;
        }
        let stale_limit = qpc_freq + qpc_freq / 2; // 1.5 seconds
        if now_qpc.saturating_sub(self.last_qpc) > stale_limit {
            return None;
        }

        let window_start = self.last_qpc.saturating_sub(qpc_freq);
        let mut count_in_window = 0usize;
        let mut oldest_ts = self.last_qpc;

        for i in 0..self.len {
            let idx = (self.head + RING_CAP - 1 - i) % RING_CAP;
            let ts = self.qpc[idx];
            if ts < window_start {
                break;
            }
            oldest_ts = ts;
            count_in_window += 1;
        }

        if count_in_window < 2 {
            return None;
        }
        let span_ticks = self.last_qpc.saturating_sub(oldest_ts);
        if span_ticks <= 0 {
            return None;
        }
        let span_sec = span_ticks as f64 / qpc_freq as f64;
        if span_sec < 0.015 {
            return None;
        }
        let fps = ((count_in_window - 1) as f64 / span_sec).clamp(1.0, 999.0) as f32;
        let ms = (1000.0 / fps as f64).clamp(0.1, 999.9) as f32;
        Some((fps, ms))
    }
}

struct SharedFps {
    self_pid: u32,
    slots: [PidSlot; MAX_SLOTS],
}

impl SharedFps {
    fn new(self_pid: u32) -> Self {
        Self {
            self_pid,
            slots: [PidSlot::default(); MAX_SLOTS],
        }
    }

    fn record_present(&mut self, pid: u32, ts: i64) {
        if pid == 0 || pid == self_pid_guard(self.self_pid) || ts <= 0 {
            return;
        }
        if let Some(slot) = self.slots.iter_mut().find(|s| s.pid == pid) {
            slot.push(ts);
            return;
        }
        let victim = if let Some(empty) = self.slots.iter_mut().find(|s| s.pid == 0) {
            empty
        } else {
            self.slots
                .iter_mut()
                .min_by_key(|s| s.last_qpc)
                .expect("non-empty slots")
        };
        *victim = PidSlot::default();
        victim.pid = pid;
        victim.push(ts);
    }
}

#[inline]
fn self_pid_guard(pid: u32) -> u32 {
    pid
}

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe extern "system" fn etw_event_callback(record: *mut EVENT_RECORD) {
    if record.is_null() {
        return;
    }
    let rec = unsafe { &*record };
    let is_present = (guid_eq(&rec.EventHeader.ProviderId, &DXGI_PROVIDER)
        && rec.EventHeader.EventDescriptor.Id == DXGI_PRESENT_START_ID)
        || (guid_eq(&rec.EventHeader.ProviderId, &D3D9_PROVIDER)
            && rec.EventHeader.EventDescriptor.Id == D3D9_PRESENT_START_ID);
    if !is_present {
        return;
    }

    let ctx = rec.UserContext as *const Mutex<SharedFps>;
    if ctx.is_null() {
        return;
    }
    let shared = unsafe { &*ctx };
    if let Ok(mut guard) = shared.lock() {
        guard.record_present(rec.EventHeader.ProcessId, rec.EventHeader.TimeStamp);
    }
}

pub struct FpsMonitor {
    qpc_freq: i64,
    session_handle: CONTROLTRACE_HANDLE,
    trace_handle: PROCESSTRACE_HANDLE,
    shared: Arc<Mutex<SharedFps>>,
    worker: Option<JoinHandle<()>>,
}

impl FpsMonitor {
    pub fn start() -> Self {
        let mut qpc_freq = 0i64;
        unsafe { QueryPerformanceFrequency(&mut qpc_freq) };
        let self_pid = unsafe { GetCurrentProcessId() };
        let shared = Arc::new(Mutex::new(SharedFps::new(self_pid)));

        let session_w: Vec<u16> = SESSION_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let mut props_buf = TracePropsBuf {
            props: unsafe { std::mem::zeroed() },
            name: [0; 64],
        };
        init_trace_props(&mut props_buf, &session_w);

        // Clean up any orphaned session from a previously killed process
        unsafe {
            ControlTraceW(
                CONTROLTRACE_HANDLE { Value: 0 },
                session_w.as_ptr(),
                &mut props_buf.props,
                EVENT_TRACE_CONTROL_STOP,
            );
        }
        init_trace_props(&mut props_buf, &session_w);

        let mut session_handle = CONTROLTRACE_HANDLE { Value: 0 };
        let err = unsafe { StartTraceW(&mut session_handle, session_w.as_ptr(), &mut props_buf.props) };
        if err != ERROR_SUCCESS {
            return Self {
                qpc_freq,
                session_handle: CONTROLTRACE_HANDLE { Value: 0 },
                trace_handle: PROCESSTRACE_HANDLE {
                    Value: INVALID_HANDLE_VALUE as u64,
                },
                shared,
                worker: None,
            };
        }

        unsafe {
            EnableTraceEx2(
                session_handle,
                &DXGI_PROVIDER,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                4,
                0x2,
                0,
                0,
                null(),
            );
            EnableTraceEx2(
                session_handle,
                &D3D9_PROVIDER,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                4,
                0x2,
                0,
                0,
                null(),
            );
        }

        let mut log_name_w = session_w.clone();
        let mut logfile: EVENT_TRACE_LOGFILEW = unsafe { std::mem::zeroed() };
        logfile.LoggerName = log_name_w.as_mut_ptr();
        logfile.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        logfile.Anonymous2.EventRecordCallback = Some(etw_event_callback);
        logfile.Context = Arc::as_ptr(&shared) as *mut _;

        let trace_handle = unsafe { OpenTraceW(&mut logfile) };
        if trace_handle.Value == INVALID_HANDLE_VALUE as u64 {
            unsafe {
                ControlTraceW(
                    session_handle,
                    session_w.as_ptr(),
                    &mut props_buf.props,
                    EVENT_TRACE_CONTROL_STOP,
                );
            }
            return Self {
                qpc_freq,
                session_handle: CONTROLTRACE_HANDLE { Value: 0 },
                trace_handle,
                shared,
                worker: None,
            };
        }

        let shared_keepalive = Arc::clone(&shared);
        let worker = thread::spawn(move || {
            let _keep = shared_keepalive;
            let handles = [trace_handle];
            unsafe {
                ProcessTrace(handles.as_ptr(), 1, null(), null());
            }
        });

        Self {
            qpc_freq,
            session_handle,
            trace_handle,
            shared,
            worker: Some(worker),
        }
    }

    pub fn read(&self) -> (f32, f32) {
        if self.qpc_freq <= 0 {
            return (0.0, 0.0);
        }
        let mut now_qpc = 0i64;
        unsafe { QueryPerformanceCounter(&mut now_qpc) };
        let fg_pid = foreground_pid();

        let Ok(guard) = self.shared.lock() else {
            return (0.0, 0.0);
        };

        if fg_pid != 0 {
            if let Some(slot) = guard.slots.iter().find(|s| s.pid == fg_pid) {
                if let Some(res) = slot.compute_fps(now_qpc, self.qpc_freq) {
                    return res;
                }
            }
        }

        // Fallback: most recently active rendering process on screen
        let mut best: Option<(i64, (f32, f32))> = None;
        for slot in &guard.slots {
            if let Some(res) = slot.compute_fps(now_qpc, self.qpc_freq) {
                if best.map_or(true, |(ts, _)| slot.last_qpc > ts) {
                    best = Some((slot.last_qpc, res));
                }
            }
        }
        best.map_or((0.0, 0.0), |(_, res)| res)
    }
}

impl Drop for FpsMonitor {
    fn drop(&mut self) {
        if self.session_handle.Value != 0 {
            let session_w: Vec<u16> = SESSION_NAME.encode_utf16().chain(std::iter::once(0)).collect();
            let mut props_buf = TracePropsBuf {
                props: unsafe { std::mem::zeroed() },
                name: [0; 64],
            };
            init_trace_props(&mut props_buf, &session_w);
            unsafe {
                ControlTraceW(
                    self.session_handle,
                    session_w.as_ptr(),
                    &mut props_buf.props,
                    EVENT_TRACE_CONTROL_STOP,
                );
            }
        }
        if self.trace_handle.Value != INVALID_HANDLE_VALUE as u64 && self.trace_handle.Value != 0 {
            unsafe {
                CloseTrace(self.trace_handle);
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn init_trace_props(buf: &mut TracePropsBuf, session_w: &[u16]) {
    unsafe {
        std::ptr::write_bytes(buf as *mut TracePropsBuf, 0, 1);
    }
    buf.props.Wnode.BufferSize = std::mem::size_of::<TracePropsBuf>() as u32;
    buf.props.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    buf.props.Wnode.ClientContext = 1; // QPC timestamp
    buf.props.BufferSize = 4; // 4 KB buffers for ultra-low RAM
    buf.props.MinimumBuffers = 2;
    buf.props.MaximumBuffers = 8;
    buf.props.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    buf.props.FlushTimer = 1; // Flush every 1s
    buf.props.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    let copy_len = session_w.len().min(buf.name.len());
    buf.name[..copy_len].copy_from_slice(&session_w[..copy_len]);
}

fn foreground_pid() -> u32 {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return 0;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_exact_fps_and_frametime_from_qpc_ring() {
        let freq = 10_000_000i64;
        let mut slot = PidSlot::default();
        slot.pid = 4242;
        // 120 FPS = step of freq / 120 ticks over 1 second
        let step = freq / 120;
        for i in 0..=120 {
            slot.push(1_000_000_000 + i * step);
        }
        let (fps, ms) = slot.compute_fps(slot.last_qpc + 1000, freq).expect("fps");
        assert!((fps - 120.0).abs() < 1.5, "fps was {fps}");
        assert!((ms - 8.33).abs() < 0.2, "ms was {ms}");
    }
}
