use std::io;
use std::net::IpAddr;
use std::time::Duration;

use ping_async::{IcmpEchoReply, IcmpEchoRequestor};

pub(crate) struct IcmpSession(IcmpEchoRequestor);

impl IcmpSession {
    pub(crate) fn open(target: IpAddr, timeout: Duration) -> io::Result<Self> {
        IcmpEchoRequestor::new(target, None, None, Some(timeout)).map(Self)
    }

    pub(crate) async fn send(&self) -> io::Result<IcmpEchoReply> {
        self.0.send().await
    }
}
