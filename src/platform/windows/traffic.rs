use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ptr;

use windows::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::PWSTR;

use crate::features::traffic::models::{
    ProcessName, TcpState, TrafficEntry, TrafficProtocol, TrafficSnapshot,
};

const TABLE_RETRIES: usize = 4;
const MAX_TABLE_ROWS: usize = 10_000;
const PROCESS_IMAGE_CAPACITY: usize = 32_768;

pub(crate) fn enumerate() -> Result<TrafficSnapshot, String> {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();

    collect_table(
        "IPv4 TCP",
        tcp_table::<MIB_TCPROW_OWNER_PID>(AF_INET.0 as u32),
        &mut entries,
        &mut warnings,
    );
    collect_table(
        "IPv6 TCP",
        tcp_table::<MIB_TCP6ROW_OWNER_PID>(AF_INET6.0 as u32),
        &mut entries,
        &mut warnings,
    );
    collect_table(
        "IPv4 UDP",
        udp_table::<MIB_UDPROW_OWNER_PID>(AF_INET.0 as u32),
        &mut entries,
        &mut warnings,
    );
    collect_table(
        "IPv6 UDP",
        udp_table::<MIB_UDP6ROW_OWNER_PID>(AF_INET6.0 as u32),
        &mut entries,
        &mut warnings,
    );

    if entries.is_empty() && warnings.len() == 4 {
        return Err(format!(
            "Windows could not enumerate any TCP or UDP tables: {}",
            warnings.join("; ")
        ));
    }
    Ok(TrafficSnapshot {
        entries,
        warnings,
        captured_at: None,
    })
}

fn collect_table(
    family: &str,
    result: Result<Vec<TrafficEntry>, String>,
    entries: &mut Vec<TrafficEntry>,
    warnings: &mut Vec<String>,
) {
    match result {
        Ok(mut rows) => entries.append(&mut rows),
        Err(error) => warnings.push(format!("{family}: {error}")),
    }
}

fn tcp_table<T: Copy + 'static>(family: u32) -> Result<Vec<TrafficEntry>, String> {
    let rows = read_owner_table::<T>(|buffer, size| unsafe {
        GetExtendedTcpTable(buffer, size, false, family, TCP_TABLE_OWNER_PID_ALL, 0)
    })?;

    if size_of::<T>() == size_of::<MIB_TCPROW_OWNER_PID>() {
        let rows = rows
            .into_iter()
            .map(|row| {
                let row = unsafe {
                    ptr::read_unaligned((&row as *const T).cast::<MIB_TCPROW_OWNER_PID>())
                };
                tcp_v4(row)
            })
            .collect();
        Ok(rows)
    } else if size_of::<T>() == size_of::<MIB_TCP6ROW_OWNER_PID>() {
        let rows = rows
            .into_iter()
            .map(|row| {
                let row = unsafe {
                    ptr::read_unaligned((&row as *const T).cast::<MIB_TCP6ROW_OWNER_PID>())
                };
                tcp_v6(row)
            })
            .collect();
        Ok(rows)
    } else {
        Err("Unexpected Windows TCP row size.".to_owned())
    }
}

fn udp_table<T: Copy + 'static>(family: u32) -> Result<Vec<TrafficEntry>, String> {
    let rows = read_owner_table::<T>(|buffer, size| unsafe {
        GetExtendedUdpTable(buffer, size, false, family, UDP_TABLE_OWNER_PID, 0)
    })?;

    if size_of::<T>() == size_of::<MIB_UDPROW_OWNER_PID>() {
        let rows = rows
            .into_iter()
            .map(|row| {
                let row = unsafe {
                    ptr::read_unaligned((&row as *const T).cast::<MIB_UDPROW_OWNER_PID>())
                };
                udp_v4(row)
            })
            .collect();
        Ok(rows)
    } else if size_of::<T>() == size_of::<MIB_UDP6ROW_OWNER_PID>() {
        let rows = rows
            .into_iter()
            .map(|row| {
                let row = unsafe {
                    ptr::read_unaligned((&row as *const T).cast::<MIB_UDP6ROW_OWNER_PID>())
                };
                udp_v6(row)
            })
            .collect();
        Ok(rows)
    } else {
        Err("Unexpected Windows UDP row size.".to_owned())
    }
}

fn read_owner_table<T: Copy>(
    mut call: impl FnMut(Option<*mut c_void>, &mut u32) -> u32,
) -> Result<Vec<T>, String> {
    let maximum_bytes = size_of::<u32>() + MAX_TABLE_ROWS * size_of::<T>();
    let mut required_bytes = 0u32;
    let status = call(None, &mut required_bytes);
    if status != ERROR_INSUFFICIENT_BUFFER.0 && status != 0 {
        return Err(format!("Windows API error {status}."));
    }

    for _ in 0..TABLE_RETRIES {
        if required_bytes as usize > maximum_bytes {
            return Err(format!(
                "Windows table size exceeds the bounded {MAX_TABLE_ROWS}-row limit."
            ));
        }
        let capacity_bytes = required_bytes
            .max(size_of::<u32>() as u32)
            .checked_add(7)
            .ok_or_else(|| "Windows table size overflowed.".to_owned())?
            / 8
            * 8;
        let capacity_words = (capacity_bytes as usize).div_ceil(size_of::<u64>());
        let mut aligned_buffer = vec![0u64; capacity_words];
        let mut reported_bytes = capacity_bytes;
        let status = call(
            Some(aligned_buffer.as_mut_ptr().cast::<c_void>()),
            &mut reported_bytes,
        );
        if status == ERROR_INSUFFICIENT_BUFFER.0 {
            required_bytes = reported_bytes.max(capacity_bytes.saturating_add(8));
            continue;
        }
        if status != 0 {
            return Err(format!("Windows API error {status}."));
        }

        let available_bytes = (capacity_words * size_of::<u64>())
            .min(reported_bytes.max(size_of::<u32>() as u32) as usize);
        if available_bytes < size_of::<u32>() {
            return Err("Windows returned a truncated table header.".to_owned());
        }
        let count = unsafe { ptr::read_unaligned(aligned_buffer.as_ptr().cast::<u32>()) } as usize;
        if count > MAX_TABLE_ROWS {
            return Err(format!(
                "Windows returned {count} rows; the per-table display limit is {MAX_TABLE_ROWS}."
            ));
        }
        let rows_bytes = count
            .checked_mul(size_of::<T>())
            .and_then(|bytes| bytes.checked_add(size_of::<u32>()))
            .ok_or_else(|| "Windows table row count overflowed.".to_owned())?;
        if rows_bytes > available_bytes {
            return Err("Windows returned an invalid table row count.".to_owned());
        }
        let rows = (0..count)
            .map(|index| unsafe {
                ptr::read_unaligned(
                    aligned_buffer
                        .as_ptr()
                        .cast::<u8>()
                        .add(size_of::<u32>() + index * size_of::<T>())
                        .cast::<T>(),
                )
            })
            .collect();
        return Ok(rows);
    }
    Err("Windows connection table changed repeatedly during refresh.".to_owned())
}

fn tcp_v4(row: MIB_TCPROW_OWNER_PID) -> TrafficEntry {
    let state = tcp_state(row.dwState);
    let is_listener = state == TcpState::Listen;
    TrafficEntry {
        protocol: TrafficProtocol::Tcp,
        local_address: IpAddr::V4(Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes())),
        local_scope_id: None,
        local_port: u16::from_be(row.dwLocalPort as u16),
        remote_address: (!is_listener)
            .then(|| IpAddr::V4(Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes()))),
        remote_scope_id: None,
        remote_port: (!is_listener).then(|| u16::from_be(row.dwRemotePort as u16)),
        tcp_state: Some(state),
        process_id: row.dwOwningPid,
        process_name: ProcessName::Unavailable("Name not loaded".to_owned()),
    }
}

fn tcp_v6(row: MIB_TCP6ROW_OWNER_PID) -> TrafficEntry {
    let state = tcp_state(row.dwState);
    let is_listener = state == TcpState::Listen;
    TrafficEntry {
        protocol: TrafficProtocol::Tcp,
        local_address: IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
        local_scope_id: Some(u32::from_be(row.dwLocalScopeId)),
        local_port: u16::from_be(row.dwLocalPort as u16),
        remote_address: (!is_listener).then(|| IpAddr::V6(Ipv6Addr::from(row.ucRemoteAddr))),
        remote_scope_id: (!is_listener).then(|| u32::from_be(row.dwRemoteScopeId)),
        remote_port: (!is_listener).then(|| u16::from_be(row.dwRemotePort as u16)),
        tcp_state: Some(state),
        process_id: row.dwOwningPid,
        process_name: ProcessName::Unavailable("Name not loaded".to_owned()),
    }
}

fn udp_v4(row: MIB_UDPROW_OWNER_PID) -> TrafficEntry {
    TrafficEntry {
        protocol: TrafficProtocol::Udp,
        local_address: IpAddr::V4(Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes())),
        local_scope_id: None,
        local_port: u16::from_be(row.dwLocalPort as u16),
        remote_address: None,
        remote_scope_id: None,
        remote_port: None,
        tcp_state: None,
        process_id: row.dwOwningPid,
        process_name: ProcessName::Unavailable("Name not loaded".to_owned()),
    }
}

fn udp_v6(row: MIB_UDP6ROW_OWNER_PID) -> TrafficEntry {
    TrafficEntry {
        protocol: TrafficProtocol::Udp,
        local_address: IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
        local_scope_id: Some(u32::from_be(row.dwLocalScopeId)),
        local_port: u16::from_be(row.dwLocalPort as u16),
        remote_address: None,
        remote_scope_id: None,
        remote_port: None,
        tcp_state: None,
        process_id: row.dwOwningPid,
        process_name: ProcessName::Unavailable("Name not loaded".to_owned()),
    }
}

fn tcp_state(state: u32) -> TcpState {
    match state {
        1 => TcpState::Closed,
        2 => TcpState::Listen,
        3 => TcpState::SynSent,
        4 => TcpState::SynReceived,
        5 => TcpState::Established,
        6 => TcpState::FinWait1,
        7 => TcpState::FinWait2,
        8 => TcpState::CloseWait,
        9 => TcpState::Closing,
        10 => TcpState::LastAck,
        11 => TcpState::TimeWait,
        12 => TcpState::DeleteTcb,
        unknown => TcpState::Unknown(unknown),
    }
}

pub(crate) fn process_names(entries: &[TrafficEntry]) -> HashMap<u32, ProcessName> {
    let process_ids: HashSet<_> = entries.iter().map(|entry| entry.process_id).collect();
    process_ids
        .into_iter()
        .map(|pid| (pid, process_name(pid)))
        .collect()
}

fn process_name(pid: u32) -> ProcessName {
    let process = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(handle) => ProcessHandle(handle),
        Err(_) => {
            return ProcessName::Unavailable(
                "Name unavailable (process exited or access denied)".to_owned(),
            );
        }
    };
    let mut path = vec![0u16; PROCESS_IMAGE_CAPACITY];
    let mut length = path.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .is_err()
    {
        return ProcessName::Unavailable(
            "Name unavailable (process exited or access denied)".to_owned(),
        );
    }
    let image = String::from_utf16_lossy(&path[..length as usize]);
    let name = std::path::Path::new(&image)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("Name unavailable")
        .to_owned();
    ProcessName::Available(name)
}

struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::{read_owner_table, tcp_state, tcp_v4, tcp_v6, udp_v4};
    use crate::features::traffic::models::{ProcessName, TcpState, TrafficProtocol};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use std::net::{TcpListener, UdpSocket};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn retries_when_windows_reports_a_growing_table_size() {
        let calls = AtomicUsize::new(0);
        let rows = read_owner_table::<u32>(|buffer, size| {
            let call = calls.fetch_add(1, Ordering::SeqCst);
            match (call, buffer) {
                (0, None) => {
                    *size = 8;
                    122
                }
                (1, Some(_)) => {
                    *size = 12;
                    122
                }
                (_, Some(buffer)) => {
                    unsafe {
                        buffer.cast::<u32>().write(2);
                        buffer.cast::<u32>().add(1).write(17);
                        buffer.cast::<u32>().add(2).write(23);
                    }
                    *size = 12;
                    0
                }
                _ => unreachable!(),
            }
        })
        .unwrap();
        assert_eq!(rows, vec![17, 23]);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn rejects_a_table_above_the_bounded_row_limit() {
        let result = read_owner_table::<u32>(|buffer, size| match buffer {
            None => {
                *size = 4;
                122
            }
            Some(buffer) => {
                unsafe { buffer.cast::<u32>().write(10_001) };
                *size = 4;
                0
            }
        });
        assert!(result.unwrap_err().contains("display limit is 10000"));
    }

    #[test]
    fn rejects_oversized_buffers_before_allocating_them() {
        let result = read_owner_table::<u32>(|_, size| {
            *size = u32::MAX;
            122
        });
        assert!(result.unwrap_err().contains("bounded 10000-row limit"));
    }

    #[test]
    fn maps_ipv4_tcp_and_udp_rows_and_decodes_network_order_ports() {
        let tcp = tcp_v4(
            windows::Win32::NetworkManagement::IpHelper::MIB_TCPROW_OWNER_PID {
                dwState: 5,
                dwLocalAddr: u32::from_ne_bytes([127, 0, 0, 1]),
                dwLocalPort: u32::from(u16::to_be(8080)),
                dwRemoteAddr: u32::from_ne_bytes([192, 0, 2, 7]),
                dwRemotePort: u32::from(u16::to_be(443)),
                dwOwningPid: 42,
            },
        );
        assert_eq!(tcp.local_address, IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(tcp.local_port, 8080);
        assert_eq!(tcp.remote_port, Some(443));
        assert_eq!(tcp.tcp_state, Some(TcpState::Established));
        assert_eq!(tcp.process_id, 42);

        let udp = udp_v4(
            windows::Win32::NetworkManagement::IpHelper::MIB_UDPROW_OWNER_PID {
                dwLocalAddr: u32::from_ne_bytes([0, 0, 0, 0]),
                dwLocalPort: u32::from(u16::to_be(53)),
                dwOwningPid: 4,
            },
        );
        assert_eq!(udp.protocol, TrafficProtocol::Udp);
        assert_eq!(udp.local_port, 53);
        assert_eq!(udp.remote_endpoint(), "—");
        assert_eq!(udp.tcp_state, None);
        assert_eq!(
            udp.process_name,
            ProcessName::Unavailable("Name not loaded".to_owned())
        );
    }

    #[test]
    fn preserves_unrecognized_tcp_states() {
        assert_eq!(tcp_state(999), TcpState::Unknown(999));
    }

    #[test]
    fn maps_ipv6_scope_and_omits_remote_endpoint_for_tcp_listeners() {
        let row = windows::Win32::NetworkManagement::IpHelper::MIB_TCP6ROW_OWNER_PID {
            ucLocalAddr: Ipv6Addr::LOCALHOST.octets(),
            dwLocalScopeId: u32::to_be(3),
            dwLocalPort: u32::from(u16::to_be(8443)),
            ucRemoteAddr: [0; 16],
            dwRemoteScopeId: 0,
            dwRemotePort: 0,
            dwState: 2,
            dwOwningPid: 8,
        };
        let listener = tcp_v6(row);
        assert_eq!(listener.local_address, IpAddr::V6(Ipv6Addr::LOCALHOST));
        assert_eq!(listener.local_scope_id, Some(3));
        assert_eq!(listener.local_port, 8443);
        assert_eq!(listener.remote_address, None);
        assert_eq!(listener.tcp_state, Some(TcpState::Listen));
    }

    #[test]
    fn enumerates_local_tcp_and_udp_sockets_with_current_process_metadata() {
        let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let tcp_port = tcp.local_addr().unwrap().port();
        let udp_port = udp.local_addr().unwrap().port();
        let process_id = std::process::id();

        let mut snapshot = super::enumerate().unwrap();
        let names = super::process_names(&snapshot.entries);
        snapshot.attach_process_names(names);

        let tcp_row = snapshot
            .entries
            .iter()
            .find(|entry| {
                entry.protocol == TrafficProtocol::Tcp
                    && entry.process_id == process_id
                    && entry.local_port == tcp_port
            })
            .expect("the local TCP listener should appear in the owner-PID table");
        assert_eq!(tcp_row.tcp_state, Some(TcpState::Listen));
        assert!(matches!(tcp_row.process_name, ProcessName::Available(_)));

        let udp_row = snapshot
            .entries
            .iter()
            .find(|entry| {
                entry.protocol == TrafficProtocol::Udp
                    && entry.process_id == process_id
                    && entry.local_port == udp_port
            })
            .expect("the local UDP endpoint should appear in the owner-PID table");
        assert_eq!(udp_row.tcp_state, None);
        assert!(matches!(udp_row.process_name, ProcessName::Available(_)));
    }
}
