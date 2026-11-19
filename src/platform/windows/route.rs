use std::net::Ipv4Addr;

#[cfg(windows)]
pub(crate) fn default_gateway_v4() -> Result<Ipv4Addr, String> {
    use windows::Win32::NetworkManagement::IpHelper::{GetBestRoute, MIB_IPFORWARDROW};

    let destination = u32::from_ne_bytes(Ipv4Addr::new(1, 1, 1, 1).octets());
    let mut best_route = MIB_IPFORWARDROW::default();
    let result = unsafe { GetBestRoute(destination, None, &mut best_route) };
    if result != 0 {
        return Err(format!(
            "Windows route lookup failed with error code {result}."
        ));
    }

    let next_hop = Ipv4Addr::from(best_route.dwForwardNextHop.to_ne_bytes());
    if next_hop.is_unspecified() {
        return Err("The best IPv4 route has no gateway next hop.".to_owned());
    }

    Ok(next_hop)
}

#[cfg(not(windows))]
pub(crate) fn default_gateway_v4() -> Result<Ipv4Addr, String> {
    Err("Default gateway discovery is available only on Windows.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::Ipv4Addr;

    #[test]
    fn decodes_windows_network_order_route_address() {
        let route_value = u32::from_ne_bytes([192, 168, 1, 1]);
        assert_eq!(
            Ipv4Addr::from(route_value.to_ne_bytes()),
            Ipv4Addr::new(192, 168, 1, 1)
        );
    }
}
