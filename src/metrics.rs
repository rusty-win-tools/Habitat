use crate::model::{City, Network, Resident, Settings, Signals};
use pulse_ui::egui::Context;
use std::{
    collections::{BTreeMap, HashMap},
    io,
    ptr::{null, null_mut},
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow},
        },
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        System::{
            Diagnostics::ToolHelp::*, Performance::*, Power::*, ProcessStatus::*,
            RemoteDesktop::ProcessIdToSessionId, Threading::*,
        },
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

pub struct Feed {
    latest: RwLock<Arc<City>>,
    settings: RwLock<Settings>,
    pub wallpaper_visible: AtomicBool,
    stop: AtomicBool,
}

impl Feed {
    pub fn latest(&self) -> Arc<City> {
        self.latest.read().unwrap().clone()
    }

    pub fn settings(&self) -> Settings {
        *self.settings.read().unwrap()
    }
}

pub struct Monitor {
    pub feed: Arc<Feed>,
    worker: Option<JoinHandle<()>>,
}

impl Monitor {
    pub fn start(ctx: Context, hwnd: isize) -> io::Result<Self> {
        let feed = Arc::new(Feed {
            latest: RwLock::new(Arc::new(City::default())),
            settings: RwLock::default(),
            wallpaper_visible: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });
        let state = feed.clone();
        let worker = thread::Builder::new()
            .name("Harbor signals".into())
            .spawn(move || {
                let mut probe = Probe::default();
                let mut city = City::default();
                while !state.stop.load(Ordering::Relaxed) {
                    let prefs = state.settings();
                    let visible = !offscreen(hwnd);
                    if prefs.paused || !(visible || state.wallpaper_visible.load(Ordering::Relaxed))
                    {
                        thread::park_timeout(Duration::from_millis(900));
                        continue;
                    }
                    if let Some(last) = probe.previous {
                        let seconds = if prefs.saving(city.signals) { 3 } else { 1 };
                        let wait = Duration::from_secs(seconds).saturating_sub(last.elapsed());
                        if !wait.is_zero() {
                            thread::park_timeout(wait);
                            continue;
                        }
                    }
                    let (apps, signals) = probe.sample();
                    if !state.settings().paused && !state.stop.load(Ordering::Relaxed) {
                        city.update(apps, signals, Instant::now());
                        *state.latest.write().unwrap() = Arc::new(city.clone());
                        if visible {
                            ctx.request_repaint();
                        }
                    }
                }
            })?;
        Ok(Self {
            feed,
            worker: Some(worker),
        })
    }

    pub fn configure(&self, settings: Settings) {
        if self.feed.settings() != settings {
            *self.feed.settings.write().unwrap() = settings;
            if let Some(worker) = &self.worker {
                worker.thread().unpark();
            }
        }
    }

    pub fn stopped(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.feed.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn cloaked(hwnd: HWND) -> bool {
    let mut flags = 0u32;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&raw mut flags).cast(),
            size_of::<u32>() as u32,
        );
    }
    flags != 0
}

pub fn offscreen(window: isize) -> bool {
    let hwnd = window as HWND;
    !hwnd.is_null()
        && unsafe {
            IsIconic(hwnd) != 0
                || cloaked(hwnd)
                || MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL).is_null()
        }
}

#[derive(Default)]
struct Probe {
    previous: Option<Instant>,
    system: Option<CpuTimes>,
    tasks: HashMap<u32, TaskTime>,
    adapters: Option<HashMap<u64, Network>>,
    disk: Option<Disk>,
}

impl Probe {
    fn sample(&mut self) -> (Option<Vec<Resident>>, Signals) {
        let now = Instant::now();
        let elapsed = self
            .previous
            .replace(now)
            .map(|then| now.saturating_duration_since(then).as_secs_f64())
            .filter(|seconds| (0.05..15.).contains(seconds));
        if elapsed.is_none() {
            self.system = None;
            self.disk = Disk::open();
        }
        let system = CpuTimes::read();
        let cpu = self.system.zip(system).and_then(|(a, b)| a.load(b));
        self.system = system;
        let adapters = adapter_totals();
        let network = self
            .adapters
            .as_ref()
            .zip(adapters.as_ref())
            .zip(elapsed)
            .map(|((old, new), seconds)| throughput(old, new, seconds));
        self.adapters = adapters;
        let mut signals = Signals {
            cpu,
            network,
            disk: self.disk.as_mut().and_then(Disk::read),
            ..Default::default()
        };
        let mut power = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut power) } != 0 {
            signals.battery = battery(power.BatteryFlag, power.BatteryLifePercent);
            signals.unplugged = power.ACLineStatus == 0;
            signals.saver = power.SystemStatusFlag == 1;
        }
        let mut next = HashMap::new();
        let apps = applications(&self.tasks, &mut next, elapsed);
        self.tasks = next;
        (apps, signals)
    }
}

fn battery(flags: u8, level: u8) -> Option<u8> {
    (flags & 128 == 0 && level <= 100).then_some(level)
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

#[derive(Clone, Copy)]
struct CpuTimes {
    total: u64,
    idle: u64,
}

impl CpuTimes {
    fn read() -> Option<Self> {
        let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
        (unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0).then(|| Self {
            total: ticks(kernel).saturating_add(ticks(user)),
            idle: ticks(idle),
        })
    }

    fn load(self, new: Self) -> Option<f32> {
        // The kernel counter includes idle time.
        let total = new.total.checked_sub(self.total)?;
        let busy = total.checked_sub(new.idle.checked_sub(self.idle)?)?;
        if total == 0 {
            return None;
        }
        Some(busy as f32 / total as f32)
    }
}

#[derive(Clone, Copy)]
struct TaskTime {
    born: u64,
    total: u64,
}

impl TaskTime {
    fn load(self, new: Self, capacity: f64) -> Option<f32> {
        if self.born != new.born || capacity <= 0. {
            return None;
        }
        Some((new.total.checked_sub(self.total)? as f64 / capacity).min(1.) as f32)
    }
}

unsafe extern "system" fn collect_window(hwnd: HWND, state: LPARAM) -> i32 {
    // EnumWindows invokes the callback synchronously on the calling thread.
    let windows = unsafe { &mut *(state as *mut HashMap<u32, u32>) };
    unsafe {
        if IsWindowVisible(hwnd) == 0 || hwnd == GetShellWindow() {
            return 1;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if style & WS_EX_TOOLWINDOW != 0
            || (style & WS_EX_APPWINDOW == 0 && !GetWindow(hwnd, GW_OWNER).is_null())
            || cloaked(hwnd)
        {
            return 1;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || (pid != std::process::id() && GetWindowTextLengthW(hwnd) == 0) {
            return 1;
        }
        let app = FindWindowExW(hwnd, null_mut(), w!("Windows.UI.Core.CoreWindow"), null());
        if !app.is_null() {
            GetWindowThreadProcessId(app, &mut pid);
        }
        *windows.entry(pid).or_default() += 1;
    }
    1
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn processes() -> Option<Vec<(u32, String)>> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    let snapshot = Handle(snapshot);
    let mut row = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    unsafe {
        if Process32FirstW(snapshot.0, &mut row) == 0 {
            return None;
        }
        loop {
            let len = row
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(row.szExeFile.len());
            if len != 0 {
                out.push((
                    row.th32ProcessID,
                    String::from_utf16_lossy(&row.szExeFile[..len]),
                ));
            }
            if Process32NextW(snapshot.0, &mut row) == 0 {
                return (GetLastError() == ERROR_NO_MORE_FILES).then_some(out);
            }
        }
    }
}

fn usage(pid: u32) -> (Option<TaskTime>, Option<u64>) {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return (None, None);
        }
        let process = Handle(process);
        let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
        let time = (GetProcessTimes(process.0, &mut start, &mut end, &mut kernel, &mut user) != 0)
            .then(|| TaskTime {
                born: ticks(start),
                total: ticks(kernel).saturating_add(ticks(user)),
            });
        let mut memory = PROCESS_MEMORY_COUNTERS::default();
        let size = size_of_val(&memory) as u32;
        let working_set = (K32GetProcessMemoryInfo(process.0, &mut memory, size) != 0)
            .then_some(memory.WorkingSetSize as u64);
        (time, working_set)
    }
}

fn session(pid: u32) -> Option<u32> {
    let mut id = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut id) } != 0).then_some(id)
}

fn applications(
    old: &HashMap<u32, TaskTime>,
    next: &mut HashMap<u32, TaskTime>,
    elapsed: Option<f64>,
) -> Option<Vec<Resident>> {
    let mut windows: HashMap<u32, u32> = HashMap::new();
    if unsafe { EnumWindows(Some(collect_window), (&raw mut windows) as LPARAM) } == 0 {
        return None;
    }
    let tasks = processes()?;
    let mut groups = BTreeMap::<String, Resident>::new();
    for (pid, exe) in &tasks {
        if let Some(count) = windows.get(pid) {
            let app = groups.entry(exe.to_lowercase()).or_default();
            app.exe.clone_from(exe);
            app.windows += count;
        }
    }
    let our_session = session(std::process::id());
    let cores = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1);
    let capacity = elapsed.map(|s| s * f64::from(cores) * 10_000_000.);
    for (pid, name) in tasks {
        let Some(app) = groups.get_mut(&name.to_lowercase()) else {
            continue;
        };
        if !windows.contains_key(&pid) && (our_session.is_none() || session(pid) != our_session) {
            continue;
        }
        app.processes += 1;
        let (time, memory) = usage(pid);
        if let Some(bytes) = memory {
            app.memory = Some(app.memory.unwrap_or_default().saturating_add(bytes));
        }
        let mut measured = false;
        if let Some(time) = time {
            next.insert(pid, time);
            if let Some(load) = old
                .get(&pid)
                .zip(capacity)
                .and_then(|(a, c)| a.load(time, c))
            {
                measured = true;
                app.cpu = Some((app.cpu.unwrap_or_default() + load).min(1.));
            }
        }
        app.partial |= memory.is_none() || time.is_none() || (capacity.is_some() && !measured);
    }
    Some(groups.into_values().collect())
}

fn adapter_totals() -> Option<HashMap<u64, Network>> {
    let mut table = null_mut();
    unsafe {
        if GetIfTable2(&mut table) != NO_ERROR || table.is_null() {
            return None;
        }
        // IP Helper owns a variable-length array, not the single placeholder row
        // in the C header. Copy only cumulative octet counters before releasing it.
        let rows = std::slice::from_raw_parts(
            (&raw const (*table).Table).cast::<MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        );
        let counters = rows
            .iter()
            .filter(|r| {
                r.OperStatus == IfOperStatusUp
                    && !matches!(r.Type, IF_TYPE_SOFTWARE_LOOPBACK | IF_TYPE_TUNNEL)
            })
            .map(|r| {
                (
                    r.InterfaceLuid.Value,
                    Network {
                        received: r.InOctets,
                        sent: r.OutOctets,
                    },
                )
            })
            .collect();
        FreeMibTable(table.cast());
        Some(counters)
    }
}

fn throughput(old: &HashMap<u64, Network>, new: &HashMap<u64, Network>, seconds: f64) -> Network {
    let mut rate = Network::default();
    for (adapter, bytes) in new {
        if let Some(prev) = old.get(adapter) {
            rate.received = rate
                .received
                .saturating_add(bytes.received.saturating_sub(prev.received));
            rate.sent = rate
                .sent
                .saturating_add(bytes.sent.saturating_sub(prev.sent));
        }
    }
    rate.received = (rate.received as f64 / seconds) as u64;
    rate.sent = (rate.sent as f64 / seconds) as u64;
    rate
}

struct Disk {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Disk {
    fn open() -> Option<Self> {
        let mut query = null_mut();
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut query) != 0 {
                return None;
            }
            let mut disk = Self {
                query,
                counter: null_mut(),
            };
            (PdhAddEnglishCounterW(
                query,
                w!(r"\PhysicalDisk(_Total)\Disk Bytes/sec"),
                0,
                &mut disk.counter,
            ) == 0)
                .then_some(disk)
        }
    }

    fn read(&mut self) -> Option<u64> {
        let mut result = PDH_FMT_COUNTERVALUE::default();
        unsafe {
            if PdhCollectQueryData(self.query) != 0
                || PdhGetFormattedCounterValue(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    null_mut(),
                    &mut result,
                ) != 0
                || !matches!(
                    result.CStatus,
                    PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
                )
            {
                return None;
            }
            let rate = result.Anonymous.doubleValue;
            (rate.is_finite() && rate >= 0.).then_some(rate as u64)
        }
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_resets_reused_pids_and_zero_intervals_are_not_activity() {
        let a = CpuTimes {
            total: 80,
            idle: 30,
        };
        assert_eq!(a.load(a), None);
        assert_eq!(
            a.load(CpuTimes {
                total: 100,
                idle: 45
            }),
            Some(0.25)
        );
        assert_eq!(a.load(CpuTimes { total: 10, idle: 0 }), None);
        let first = TaskTime { born: 1, total: 45 };
        assert_eq!(first.load(TaskTime { born: 2, total: 90 }, 100.), None);
        assert_eq!(
            first.load(TaskTime { born: 1, total: 70 }, 100.),
            Some(0.25)
        );
        assert_eq!(battery(128, 100), None);
        assert_eq!(battery(0, 255), None);
        assert_eq!(battery(8, 0), Some(0));
    }

    #[test]
    fn new_adapters_and_wrapped_counters_do_not_spike_throughput() {
        let counters = |received, sent| Network { received, sent };
        let old = HashMap::from([(1, counters(300, 9)), (2, counters(800, 0))]);
        let new = HashMap::from([(1, counters(2, 29)), (3, counters(u64::MAX, 80))]);
        let rate = throughput(&old, &new, 2.);
        assert_eq!((rate.received, rate.sent), (0, 10));
    }

    #[test]
    fn windows_probe_reads_its_own_process_and_live_counters() {
        let pid = std::process::id();
        assert!(processes().unwrap().iter().any(|(id, _)| *id == pid));
        let (time, memory) = usage(pid);
        assert!(time.is_some() && memory.is_some_and(|bytes| bytes > 0));
        let mut probe = Probe::default();
        let (_, first) = probe.sample();
        assert!(first.cpu.is_none() && first.network.is_none());
        thread::sleep(Duration::from_millis(125));
        let (_, next) = probe.sample();
        assert!(next.cpu.is_some_and(|n| (0.0..=1.).contains(&n)));
    }
}
