pub mod tailscale;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStatus {
    pub provider: String,
    pub installed: bool,
    pub connected: bool,
    pub backend_state: Option<String>,
    pub ipv4: Option<String>,
    pub lan_ipv4: Option<String>,
    pub dns_name: Option<String>,
    pub suggested_https_url: Option<String>,
    pub suggested_lan_url: Option<String>,
    pub message: String,
}

pub trait NetworkProvider: Send + Sync {
    fn status(&self) -> NetworkStatus;
}

pub use tailscale::TailscaleNetworkProvider;
