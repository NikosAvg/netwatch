//! What Windows tells us about sockets, programs and the clock.

use netstat2::{get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// One TCP socket and the program that has it.
pub struct Socket {
    pub app: String,
    pub pid: u32,
    pub local: SocketAddr,
    pub remote: SocketAddr,
    pub listening: bool,
    pub established: bool,
}

fn processes() -> Result<System, String> {
    let mut system = System::new().map_err(|e| format!("could not list programs: {e}"))?;
    let what = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    Ok(system)
}

/// Windows only reports the far end of TCP sockets, so UDP is left out.
pub fn sockets() -> Result<Vec<Socket>, String> {
    let families = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
    let found = get_sockets_info(families, ProtocolFlags::TCP).map_err(|e| format!("could not list connections: {e}"))?;
    let system = processes()?;
    let names: HashMap<u32, String> = system
        .processes()
        .iter()
        .map(|(pid, p)| (pid.as_u32(), crate::sys::program_name(&p.name().to_string_lossy())))
        .collect();
    Ok(found
        .into_iter()
        .filter_map(|info| {
            let ProtocolSocketInfo::Tcp(tcp) = info.protocol_socket_info else { return None };
            let pid = info.associated_pids.first().copied()?;
            // Sockets that are closing belong to no process any more.
            let app = names.get(&pid).cloned().unwrap_or_else(|| "System".to_string());
            Some(Socket {
                app,
                pid,
                local: SocketAddr::new(tcp.local_addr, tcp.local_port),
                remote: SocketAddr::new(tcp.remote_addr, tcp.remote_port),
                listening: tcp.state == TcpState::Listen,
                established: tcp.state == TcpState::Established,
            })
        })
        .collect())
}

/// The program file of a running app that is using the network.
pub fn program_path(app: &str) -> Option<PathBuf> {
    let pids: Vec<u32> = sockets().ok()?.into_iter().filter(|s| s.app == app).map(|s| s.pid).collect();
    let system = processes().ok()?;
    pids.iter().find_map(|pid| system.process(sysinfo::Pid::from_u32(*pid))?.exe().map(PathBuf::from))
}

/// The same layout as the Windows SYSTEMTIME structure.
#[repr(C)]
#[derive(Default)]
struct Time {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millisecond: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemTime(time: *mut Time);
    fn GetLocalTime(time: *mut Time);
}

/// Seconds east of UTC.
pub fn utc_offset() -> i64 {
    let (mut utc, mut local) = (Time::default(), Time::default());
    // Both calls only fill in the structure they are given.
    unsafe {
        GetSystemTime(&mut utc);
        GetLocalTime(&mut local);
    }
    let seconds = |t: &Time| t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64;
    crate::usage::offset_between((utc.weekday, seconds(&utc)), (local.weekday, seconds(&local)))
}
