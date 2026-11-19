use std::net::IpAddr;
use std::time::{Duration, Instant};

use hickory_resolver::config::{
    CLOUDFLARE, GOOGLE, NameServerConfig, QUAD9, ResolverConfig, ResolverOpts,
};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::net::{DnsError, NetError};
use hickory_resolver::proto::op::ResponseCode;
use hickory_resolver::proto::rr::{RData, Record};
use hickory_resolver::{ResolverBuilder, TokioResolver};

use super::models::{DNS_RETRIES, DNS_TIMEOUT, DnsAnswer, DnsQuery, ResolverId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum DnsQueryError {
    NxDomain,
    NoData,
    Timeout,
    Failed(String),
}

#[derive(Clone, Debug)]
pub(crate) struct DnsResponse {
    pub(crate) elapsed: Duration,
    pub(crate) answers: Vec<DnsAnswer>,
}

pub(crate) type BoxFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

pub(crate) trait DnsProvider: Send + Sync {
    fn resolver_id(&self) -> ResolverId;
    fn query<'a>(
        &'a self,
        query: &'a DnsQuery,
    ) -> BoxFuture<'a, Result<DnsResponse, DnsQueryError>>;
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HickoryProvider {
    resolver: ResolverId,
}

impl HickoryProvider {
    pub(crate) const fn new(resolver: ResolverId) -> Self {
        Self { resolver }
    }
}

impl DnsProvider for HickoryProvider {
    fn resolver_id(&self) -> ResolverId {
        self.resolver
    }

    fn query<'a>(
        &'a self,
        query: &'a DnsQuery,
    ) -> BoxFuture<'a, Result<DnsResponse, DnsQueryError>> {
        Box::pin(async move {
            let started = Instant::now();
            let resolver = build_resolver(self.resolver, query.custom_resolver)?;
            let lookup = resolver
                .lookup(query.name.clone(), query.record_type.record_type())
                .await
                .map_err(map_query_error)?;
            let answers = lookup.answers().iter().filter_map(map_answer).collect();
            Ok(DnsResponse {
                elapsed: started.elapsed(),
                answers,
            })
        })
    }
}

fn build_resolver(
    id: ResolverId,
    custom: Option<IpAddr>,
) -> Result<hickory_resolver::Resolver<TokioRuntimeProvider>, DnsQueryError> {
    let mut builder: ResolverBuilder<TokioRuntimeProvider> = if id == ResolverId::WindowsSystem {
        TokioResolver::builder_tokio().map_err(|error| {
            DnsQueryError::Failed(format!("Could not read Windows DNS configuration: {error}"))
        })?
    } else {
        let servers: Vec<NameServerConfig> = match id {
            ResolverId::Google => GOOGLE.udp_and_tcp().collect(),
            ResolverId::Cloudflare => CLOUDFLARE.udp_and_tcp().collect(),
            ResolverId::Quad9 => QUAD9.udp_and_tcp().collect(),
            ResolverId::Custom => {
                let address = custom.ok_or_else(|| {
                    DnsQueryError::Failed("Enter a custom resolver IP address.".to_owned())
                })?;
                vec![NameServerConfig::udp_and_tcp(address)]
            }
            ResolverId::WindowsSystem => unreachable!(),
        };
        TokioResolver::builder_with_config(
            ResolverConfig::from_name_servers(servers),
            TokioRuntimeProvider::default(),
        )
    };
    let options: &mut ResolverOpts = builder.options_mut();
    options.timeout = DNS_TIMEOUT;
    options.attempts = DNS_RETRIES;
    options.num_concurrent_reqs = 2;
    options.preserve_intermediates = true;
    builder
        .build()
        .map_err(|error| DnsQueryError::Failed(format!("Could not prepare DNS resolver: {error}")))
}

fn map_query_error(error: NetError) -> DnsQueryError {
    match error {
        NetError::Timeout => DnsQueryError::Timeout,
        NetError::Dns(DnsError::NoRecordsFound(records)) => match records.response_code {
            ResponseCode::NXDomain => DnsQueryError::NxDomain,
            ResponseCode::NoError => DnsQueryError::NoData,
            code => DnsQueryError::Failed(format!("DNS server returned {code}.")),
        },
        error => DnsQueryError::Failed(error.to_string()),
    }
}

pub(crate) fn map_answer(record: &Record) -> Option<DnsAnswer> {
    let value = match &record.data {
        RData::A(address) => address.to_string(),
        RData::AAAA(address) => address.to_string(),
        RData::CNAME(name) => name.to_string(),
        RData::MX(mx) => format!("{} {}", mx.preference, mx.exchange),
        RData::NS(name) => name.to_string(),
        RData::TXT(txt) => txt
            .txt_data
            .iter()
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect::<Vec<_>>()
            .join(" | "),
        _ => return None,
    };
    Some(DnsAnswer {
        owner: record.name.to_string(),
        ttl_seconds: record.ttl,
        value,
    })
}

#[cfg(test)]
mod tests {
    use super::{DnsQueryError, map_answer, map_query_error};
    use hickory_resolver::net::{DnsError, NetError, NoRecords};
    use hickory_resolver::proto::op::ResponseCode;
    use hickory_resolver::proto::rr::rdata::{A, AAAA, CNAME, MX, NS, TXT};
    use hickory_resolver::proto::rr::{Name, RData, Record};
    use std::net::{Ipv4Addr, Ipv6Addr};

    fn record(data: RData) -> Record {
        Record::from_rdata(Name::from_ascii("example.com.").unwrap(), 60, data)
    }

    #[test]
    fn maps_all_required_record_types_and_keeps_owner_and_ttl() {
        let answers = [
            record(RData::A(A::from(Ipv4Addr::new(192, 0, 2, 1)))),
            record(RData::AAAA(AAAA::from(Ipv6Addr::LOCALHOST))),
            record(RData::CNAME(CNAME(
                Name::from_ascii("target.example.com.").unwrap(),
            ))),
            record(RData::MX(MX::new(
                10,
                Name::from_ascii("mail.example.com.").unwrap(),
            ))),
            record(RData::NS(NS(Name::from_ascii("ns1.example.com.").unwrap()))),
            record(RData::TXT(TXT::from_bytes(vec![b"part one", b"part two"]))),
        ];
        let mapped: Vec<_> = answers.iter().filter_map(map_answer).collect();
        assert_eq!(mapped.len(), 6);
        assert!(
            mapped
                .iter()
                .all(|answer| answer.owner == "example.com." && answer.ttl_seconds == 60)
        );
        assert_eq!(mapped[0].value, "192.0.2.1");
        assert_eq!(mapped[1].value, "::1");
        assert_eq!(mapped[2].value, "target.example.com.");
        assert_eq!(mapped[3].value, "10 mail.example.com.");
        assert_eq!(mapped[4].value, "ns1.example.com.");
        assert_eq!(mapped[5].value, "part one | part two");
    }

    #[test]
    fn distinguishes_negative_dns_responses_from_timeouts_and_other_errors() {
        let query = hickory_resolver::proto::op::Query::query(
            Name::from_ascii("missing.example.").unwrap(),
            hickory_resolver::proto::rr::RecordType::A,
        );
        assert_eq!(map_query_error(NetError::Timeout), DnsQueryError::Timeout);
        assert_eq!(
            map_query_error(NetError::Dns(DnsError::NoRecordsFound(NoRecords::new(
                query.clone(),
                ResponseCode::NXDomain
            )))),
            DnsQueryError::NxDomain,
        );
        assert_eq!(
            map_query_error(NetError::Dns(DnsError::NoRecordsFound(NoRecords::new(
                query,
                ResponseCode::NoError
            )))),
            DnsQueryError::NoData,
        );
    }
}
