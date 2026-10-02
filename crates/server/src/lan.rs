use std::net::{IpAddr, Ipv4Addr, UdpSocket};

const PROBES: [&str; 4] = [
    "192.0.2.1:9",
    "192.168.255.255:9",
    "10.255.255.255:9",
    "172.31.255.255:9",
];

pub fn address() -> Option<IpAddr> {
    PROBES.iter().find_map(|probe| {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        socket.connect(probe).ok()?;
        let ip = socket.local_addr().ok()?.ip();
        (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
    })
}
