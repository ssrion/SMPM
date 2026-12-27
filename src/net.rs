//! Reads the byte counters Windows keeps for each network adapter.
//!
//! Nothing is sent over the network: this measures traffic that is already
//! passing through, the same numbers Task Manager shows.

use std::time::Instant;
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST,
    GetAdaptersAddresses, GetBestInterfaceEx, GetIfEntry2, IF_TYPE_SOFTWARE_LOOPBACK,
    IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub guid: String,
    pub name: String,
    pub index: u32,
    pub up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counters {
    /// Interface index, so a switch of adapter is not mistaken for traffic.
    pub index: u32,
    pub received: u64,
    pub sent: u64,
}

/// Bytes per second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rate {
    pub down: f64,
    pub up: f64,
}

/// The adapters `ipconfig` lists, without the loopback one.
pub fn adapters() -> Vec<Adapter> {
    let flags =
        GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut bytes = 16 * 1024u32;
    // The list can grow between two calls, so allow a few attempts.
    for _ in 0..4 {
        // u64 elements keep the buffer aligned for the structures inside it.
        let mut buffer = vec![0u64; bytes.div_ceil(8) as usize];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let result =
            unsafe { GetAdaptersAddresses(AF_UNSPEC.0.into(), flags, None, Some(first), &mut bytes) };
        if result == ERROR_BUFFER_OVERFLOW.0 {
            continue;
        }
        if result != NO_ERROR.0 {
            break;
        }

        let mut found = Vec::new();
        let mut next = first.cast_const();
        while let Some(a) = unsafe { next.as_ref() } {
            next = a.Next;
            if a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let index = match unsafe { a.Anonymous1.Anonymous.IfIndex } {
                0 => a.Ipv6IfIndex,
                v4 => v4,
            };
            found.push(Adapter {
                guid: unsafe { a.AdapterName.to_string() }.unwrap_or_default(),
                name: unsafe { a.FriendlyName.to_string() }.unwrap_or_default(),
                index,
                up: a.OperStatus == IfOperStatusUp,
            });
        }
        return found;
    }
    Vec::new()
}

/// The adapter Windows would use to reach the internet. This only looks at the
/// routing table; no packet goes to the address.
fn internet_index() -> Option<u32> {
    let mut v4 = SOCKADDR_IN { sin_family: AF_INET, ..Default::default() };
    v4.sin_addr.S_un.S_addr = u32::from_ne_bytes([8, 8, 8, 8]);
    let mut v6 = SOCKADDR_IN6 { sin6_family: AF_INET6, ..Default::default() };
    v6.sin6_addr.u.Byte = "2001:4860:4860::8888".parse::<std::net::Ipv6Addr>().ok()?.octets();

    let targets: [*const SOCKADDR; 2] = [(&raw const v4).cast(), (&raw const v6).cast()];
    targets.into_iter().find_map(|target| {
        let mut index = 0;
        (unsafe { GetBestInterfaceEx(target, &mut index) } == NO_ERROR.0 && index != 0).then_some(index)
    })
}

/// Current counters, or `None` when the adapter is missing or disconnected.
pub fn read(adapter: Option<&str>) -> Option<Counters> {
    let index = match adapter {
        None => internet_index()?,
        Some(guid) => adapters().into_iter().find(|a| a.guid.eq_ignore_ascii_case(guid))?.index,
    };
    let mut row = MIB_IF_ROW2 { InterfaceIndex: index, ..Default::default() };
    (unsafe { GetIfEntry2(&mut row) } == NO_ERROR && row.OperStatus == IfOperStatusUp).then_some(Counters {
        index,
        received: row.InOctets,
        sent: row.OutOctets,
    })
}

/// Turns successive counter readings into a speed.
#[derive(Default)]
pub struct Sampler {
    last: Option<(Counters, Instant)>,
}

impl Sampler {
    pub fn update(&mut self, now: Option<Counters>, at: Instant) -> Option<Rate> {
        let Some(now) = now else {
            self.last = None;
            return None;
        };
        let previous = self.last.replace((now, at));
        let Some((before, then)) = previous.filter(|(c, _)| c.index == now.index) else {
            return Some(Rate::default());
        };
        let seconds = at.duration_since(then).as_secs_f64();
        if seconds <= 0.0 {
            return Some(Rate::default());
        }
        // saturating_sub: a driver reset sets the counters back to zero.
        Some(Rate {
            down: now.received.saturating_sub(before.received) as f64 / seconds,
            up: now.sent.saturating_sub(before.sent) as f64 / seconds,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn counters(index: u32, received: u64, sent: u64) -> Option<Counters> {
        Some(Counters { index, received, sent })
    }

    #[test]
    fn speed_is_the_difference_over_time() {
        let (mut s, t) = (Sampler::default(), Instant::now());
        assert_eq!(s.update(counters(1, 1_000_000, 500), t), Some(Rate::default()));
        let rate = s.update(counters(1, 3_000_000, 1_500), t + Duration::from_secs(2));
        assert_eq!(rate, Some(Rate { down: 1_000_000.0, up: 500.0 }));
    }

    #[test]
    fn no_spike_when_the_adapter_changes_or_resets() {
        let (mut s, t) = (Sampler::default(), Instant::now());
        s.update(counters(1, 10, 10), t);
        let second = Duration::from_secs(1);
        assert_eq!(s.update(counters(2, 9_000_000, 9_000_000), t + second), Some(Rate::default()));
        assert_eq!(s.update(counters(2, 0, 0), t + second * 2), Some(Rate::default()));
    }

    #[test]
    fn offline_then_back() {
        let (mut s, t) = (Sampler::default(), Instant::now());
        s.update(counters(1, 10, 10), t);
        assert_eq!(s.update(None, t + Duration::from_secs(1)), None);
        assert_eq!(s.update(counters(1, 9_999, 9_999), t + Duration::from_secs(2)), Some(Rate::default()));
    }

    #[test]
    fn windows_calls_do_not_fail() {
        for a in adapters() {
            assert!(!a.guid.is_empty() && !a.name.is_empty());
        }
        let _ = read(None);
        assert_eq!(read(Some("{00000000-0000-0000-0000-000000000000}")), None);
    }
}
