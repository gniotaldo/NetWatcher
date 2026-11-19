use std::net::IpAddr;
use std::time::Duration;

use hickory_resolver::proto::rr::{Name, RecordType};

pub(crate) const DNS_TIMEOUT: Duration = Duration::from_secs(4);
pub(crate) const DNS_RETRIES: usize = 1;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum ResolverId {
    WindowsSystem,
    Google,
    Cloudflare,
    Quad9,
    Custom,
}

impl ResolverId {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::WindowsSystem => "Windows configured DNS",
            Self::Google => "Google Public DNS",
            Self::Cloudflare => "Cloudflare DNS",
            Self::Quad9 => "Quad9",
            Self::Custom => "Custom resolver",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DnsRecordType {
    A,
    Aaaa,
    Cname,
    Mx,
    Ns,
    Txt,
}

impl DnsRecordType {
    pub(crate) const ALL: [Self; 6] = [
        Self::A,
        Self::Aaaa,
        Self::Cname,
        Self::Mx,
        Self::Ns,
        Self::Txt,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::Aaaa => "AAAA",
            Self::Cname => "CNAME",
            Self::Mx => "MX",
            Self::Ns => "NS",
            Self::Txt => "TXT",
        }
    }

    pub(crate) const fn record_type(self) -> RecordType {
        match self {
            Self::A => RecordType::A,
            Self::Aaaa => RecordType::AAAA,
            Self::Cname => RecordType::CNAME,
            Self::Mx => RecordType::MX,
            Self::Ns => RecordType::NS,
            Self::Txt => RecordType::TXT,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum QueryState {
    Pending,
    Running,
    Success,
    NoData,
    NxDomain,
    Timeout,
    Cancelled,
    Error(String),
}

impl QueryState {
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Pending => "Waiting",
            Self::Running => "Querying",
            Self::Success => "Success",
            Self::NoData => "No records for this type",
            Self::NxDomain => "Domain does not exist (NXDOMAIN)",
            Self::Timeout => "Timed out",
            Self::Cancelled => "Stopped",
            Self::Error(_) => "Error",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DnsAnswer {
    pub(crate) owner: String,
    pub(crate) ttl_seconds: u32,
    pub(crate) value: String,
}

#[derive(Clone, Debug)]
pub(crate) struct DnsQuery {
    pub(crate) name: Name,
    pub(crate) record_type: DnsRecordType,
    pub(crate) custom_resolver: Option<IpAddr>,
    pub(crate) resolvers: Vec<ResolverId>,
}

#[derive(Clone, Debug)]
pub(crate) struct ResolverResult {
    pub(crate) resolver: ResolverId,
    pub(crate) state: QueryState,
    pub(crate) elapsed: Option<Duration>,
    pub(crate) answers: Vec<DnsAnswer>,
}

impl ResolverResult {
    pub(crate) fn pending(resolver: ResolverId) -> Self {
        Self {
            resolver,
            state: QueryState::Pending,
            elapsed: None,
            answers: Vec::new(),
        }
    }
}

pub(crate) fn validate_domain(input: &str) -> Result<Name, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter a domain name.".to_owned());
    }
    if input.len() > 1024
        || input.chars().any(char::is_whitespace)
        || input.contains(['/', '\\', '*'])
    {
        return Err("Enter a valid DNS domain name.".to_owned());
    }
    if input.parse::<IpAddr>().is_ok() {
        return Err("Enter a domain name, not an IP address.".to_owned());
    }
    let absolute = if input.ends_with('.') {
        input.to_owned()
    } else {
        format!("{input}.")
    };
    let name =
        Name::from_utf8(&absolute).map_err(|_| "Enter a valid DNS domain name.".to_owned())?;
    if name.to_ascii().len() > 254 || name.num_labels() < 2 {
        return Err("Enter a domain with at least two labels.".to_owned());
    }
    Ok(name)
}

pub(crate) fn validate_custom_resolver(input: &str) -> Result<IpAddr, String> {
    let address = input
        .trim()
        .parse::<IpAddr>()
        .map_err(|_| "Enter an IPv4 or IPv6 resolver address.".to_owned())?;
    if address.is_unspecified() || address.is_multicast() {
        return Err("The custom resolver address cannot be unspecified or multicast.".to_owned());
    }
    Ok(address)
}

#[cfg(test)]
mod tests {
    use super::{DnsRecordType, ResolverId, validate_custom_resolver, validate_domain};

    #[test]
    fn accepts_ascii_idn_and_trailing_dot_domains() {
        assert_eq!(
            validate_domain("example.com").unwrap().to_ascii(),
            "example.com."
        );
        assert_eq!(
            validate_domain("bücher.example.").unwrap().to_ascii(),
            "xn--bcher-kva.example."
        );
    }

    #[test]
    fn rejects_invalid_domain_inputs() {
        for input in [
            "",
            "  ",
            "127.0.0.1",
            "*.example.com",
            "bad/name.example",
            "example..com",
            "localhost",
        ] {
            assert!(validate_domain(input).is_err(), "accepted {input:?}");
        }
    }

    #[test]
    fn custom_resolver_requires_a_usable_ip_literal() {
        assert_eq!(
            validate_custom_resolver("192.168.1.1").unwrap().to_string(),
            "192.168.1.1"
        );
        assert!(validate_custom_resolver("dns.example.com").is_err());
        assert!(validate_custom_resolver("0.0.0.0").is_err());
        assert!(validate_custom_resolver("224.0.0.1").is_err());
    }

    #[test]
    fn provider_labels_and_query_types_are_stable() {
        assert_eq!(ResolverId::WindowsSystem.label(), "Windows configured DNS");
        assert_eq!(
            DnsRecordType::ALL.map(DnsRecordType::label),
            ["A", "AAAA", "CNAME", "MX", "NS", "TXT"]
        );
    }
}
