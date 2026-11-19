use std::collections::HashMap;
use std::net::IpAddr;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TrafficProtocol {
    Tcp,
    Udp,
}

impl TrafficProtocol {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TcpState {
    Closed,
    Listen,
    SynSent,
    SynReceived,
    Established,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
    DeleteTcb,
    Unknown(u32),
}

impl TcpState {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Closed => "Closed",
            Self::Listen => "Listen",
            Self::SynSent => "SYN sent",
            Self::SynReceived => "SYN received",
            Self::Established => "Established",
            Self::FinWait1 => "FIN wait 1",
            Self::FinWait2 => "FIN wait 2",
            Self::CloseWait => "Close wait",
            Self::Closing => "Closing",
            Self::LastAck => "Last ACK",
            Self::TimeWait => "Time wait",
            Self::DeleteTcb => "Deleting",
            Self::Unknown(_) => "Unknown",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ProcessName {
    Available(String),
    Unavailable(String),
}

impl ProcessName {
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Available(name) => name,
            Self::Unavailable(reason) => reason,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TrafficEntry {
    pub(crate) protocol: TrafficProtocol,
    pub(crate) local_address: IpAddr,
    pub(crate) local_scope_id: Option<u32>,
    pub(crate) local_port: u16,
    pub(crate) remote_address: Option<IpAddr>,
    pub(crate) remote_scope_id: Option<u32>,
    pub(crate) remote_port: Option<u16>,
    pub(crate) tcp_state: Option<TcpState>,
    pub(crate) process_id: u32,
    pub(crate) process_name: ProcessName,
}

impl TrafficEntry {
    pub(crate) fn local_endpoint(&self) -> String {
        endpoint_label(self.local_address, self.local_scope_id, self.local_port)
    }

    pub(crate) fn remote_endpoint(&self) -> String {
        match (self.remote_address, self.remote_port) {
            (Some(address), Some(port)) => endpoint_label(address, self.remote_scope_id, port),
            _ => "—".to_owned(),
        }
    }
}

fn endpoint_label(address: IpAddr, scope_id: Option<u32>, port: u16) -> String {
    match (address, scope_id) {
        (IpAddr::V6(address), Some(scope_id)) if scope_id != 0 => {
            format!("[{address}%{scope_id}]:{port}")
        }
        (IpAddr::V6(address), _) => format!("[{address}]:{port}"),
        (IpAddr::V4(address), _) => format!("{address}:{port}"),
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TrafficSnapshot {
    pub(crate) entries: Vec<TrafficEntry>,
    pub(crate) warnings: Vec<String>,
    pub(crate) captured_at: Option<SystemTime>,
}

impl TrafficSnapshot {
    pub(crate) fn attach_process_names(&mut self, names: HashMap<u32, ProcessName>) {
        for entry in &mut self.entries {
            entry.process_name = names
                .get(&entry.process_id)
                .cloned()
                .unwrap_or_else(|| ProcessName::Unavailable("Name unavailable".to_owned()));
        }
        self.captured_at = Some(SystemTime::now());
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum TrafficSort {
    #[default]
    Process,
    ConnectionCount,
}

impl TrafficSort {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Process => "Process name",
            Self::ConnectionCount => "Connection count",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TrafficFilter {
    pub(crate) process: String,
    pub(crate) ip: String,
    pub(crate) port: String,
    pub(crate) sort: TrafficSort,
}

impl TrafficFilter {
    pub(crate) fn visible_entries<'a>(&self, entries: &'a [TrafficEntry]) -> Vec<&'a TrafficEntry> {
        let process = self.process.trim().to_lowercase();
        let ip = self.ip.trim().to_lowercase();
        let port = self.port.trim();
        let mut counts = HashMap::<u32, usize>::new();
        for entry in entries {
            *counts.entry(entry.process_id).or_default() += 1;
        }

        let mut visible: Vec<_> = entries
            .iter()
            .filter(|entry| {
                (process.is_empty() || entry.process_name.label().to_lowercase().contains(&process))
                    && (ip.is_empty()
                        || entry.local_address.to_string().to_lowercase().contains(&ip)
                        || entry.remote_address.is_some_and(|address| {
                            address.to_string().to_lowercase().contains(&ip)
                        }))
                    && (port.is_empty()
                        || entry.local_port.to_string() == port
                        || entry
                            .remote_port
                            .is_some_and(|value| value.to_string() == port))
            })
            .collect();
        visible.sort_by(|left, right| {
            let left_name = left.process_name.label().to_lowercase();
            let right_name = right.process_name.label().to_lowercase();
            let ordering = match self.sort {
                TrafficSort::Process => left_name.cmp(&right_name),
                TrafficSort::ConnectionCount => counts
                    .get(&right.process_id)
                    .cmp(&counts.get(&left.process_id))
                    .then_with(|| left_name.cmp(&right_name)),
            };
            ordering
                .then_with(|| left.local_address.cmp(&right.local_address))
                .then_with(|| left.local_port.cmp(&right.local_port))
                .then_with(|| left.protocol.label().cmp(right.protocol.label()))
        });
        visible
    }
}

#[cfg(test)]
mod tests {
    use super::{ProcessName, TcpState, TrafficEntry, TrafficFilter, TrafficProtocol, TrafficSort};
    use std::net::{IpAddr, Ipv4Addr};

    fn entry(pid: u32, name: &str, local_port: u16, remote: Option<IpAddr>) -> TrafficEntry {
        TrafficEntry {
            protocol: TrafficProtocol::Tcp,
            local_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            local_scope_id: None,
            local_port,
            remote_address: remote,
            remote_scope_id: None,
            remote_port: Some(443),
            tcp_state: Some(TcpState::Established),
            process_id: pid,
            process_name: ProcessName::Available(name.to_owned()),
        }
    }

    #[test]
    fn filters_by_process_ip_and_either_endpoint_port() {
        let entries = vec![
            entry(
                10,
                "browser.exe",
                50000,
                Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 5))),
            ),
            entry(
                11,
                "worker.exe",
                60000,
                Some(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))),
            ),
        ];
        assert_eq!(
            TrafficFilter {
                process: "BROWSER".to_owned(),
                ..TrafficFilter::default()
            }
            .visible_entries(&entries)
            .len(),
            1
        );
        assert_eq!(
            TrafficFilter {
                ip: "203.0.113".to_owned(),
                ..TrafficFilter::default()
            }
            .visible_entries(&entries)[0]
                .process_id,
            10
        );
        assert_eq!(
            TrafficFilter {
                port: "443".to_owned(),
                ..TrafficFilter::default()
            }
            .visible_entries(&entries)
            .len(),
            2
        );
    }

    #[test]
    fn sorts_by_process_name_and_descending_process_connection_count() {
        let entries = vec![
            entry(10, "zeta.exe", 50001, None),
            entry(20, "alpha.exe", 50000, None),
            entry(10, "zeta.exe", 50002, None),
        ];
        let by_name = TrafficFilter::default().visible_entries(&entries);
        assert_eq!(by_name[0].process_id, 20);

        let by_count = TrafficFilter {
            sort: TrafficSort::ConnectionCount,
            ..TrafficFilter::default()
        }
        .visible_entries(&entries);
        assert_eq!(by_count[0].process_id, 10);
        assert_eq!(by_count[1].process_id, 10);
    }

    #[test]
    fn missing_process_names_do_not_remove_rows_when_names_are_attached() {
        let mut snapshot = super::TrafficSnapshot {
            entries: vec![TrafficEntry {
                process_name: ProcessName::Unavailable("Name not loaded".to_owned()),
                ..entry(55, "unused", 53, None)
            }],
            ..super::TrafficSnapshot::default()
        };
        snapshot.attach_process_names(std::collections::HashMap::new());
        assert_eq!(snapshot.entries.len(), 1);
        assert!(matches!(
            snapshot.entries[0].process_name,
            ProcessName::Unavailable(_)
        ));
        assert!(snapshot.captured_at.is_some());
    }
}
