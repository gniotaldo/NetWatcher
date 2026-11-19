//! DNS resolver comparison feature.
mod engine;
mod models;
mod monitor;
mod provider;
pub(crate) mod view;

pub(crate) use monitor::DnsAnalyzer;
