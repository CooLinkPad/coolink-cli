use std::net::{IpAddr, UdpSocket};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use serde_json::Value;

use super::{NetworkProvider, NetworkStatus};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn detect_lan_ipv4() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() => Some(ip.to_string()),
        _ => None,
    }
}

#[derive(Default)]
pub struct TailscaleNetworkProvider;

impl TailscaleNetworkProvider {
    pub fn new() -> Self {
        Self
    }

    pub fn parse_status_json(raw_json: &str) -> NetworkStatus {
        Self::parse_status_json_with_lan(raw_json, detect_lan_ipv4())
    }

    pub fn parse_status_json_with_lan(
        raw_json: &str,
        lan_ipv4: Option<String>,
    ) -> NetworkStatus {
        let suggested_lan_url = lan_ipv4.as_ref().map(|ip| format!("http://{ip}:3840"));

        let parsed: Value = match serde_json::from_str(raw_json) {
            Ok(v) => v,
            Err(err) => {
                return NetworkStatus {
                    provider: "tailscale".into(),
                    installed: true,
                    connected: false,
                    backend_state: None,
                    ipv4: None,
                    lan_ipv4,
                    dns_name: None,
                    suggested_https_url: None,
                    suggested_lan_url,
                    message: format!("Nao foi possivel interpretar retorno do Tailscale: {err}"),
                };
            }
        };

        let backend_state = parsed
            .get("BackendState")
            .and_then(Value::as_str)
            .map(ToString::to_string);

        let connected = backend_state.as_deref() == Some("Running");

        let self_node = parsed.get("Self");
        let ipv4 = self_node
            .and_then(|node| node.get("TailscaleIPs"))
            .and_then(Value::as_array)
            .and_then(|ips| {
                ips.iter()
                    .filter_map(Value::as_str)
                    .find(|ip| ip.contains('.'))
                    .map(ToString::to_string)
            });

        let dns_name = self_node
            .and_then(|node| node.get("DNSName"))
            .and_then(Value::as_str)
            .map(|name| name.trim_end_matches('.').to_string())
            .filter(|name| !name.is_empty());

        let suggested_https_url = dns_name.as_ref().map(|dns| format!("https://{dns}"));

        let message = if connected {
            match (&ipv4, &dns_name) {
                (Some(ip), Some(dns)) => format!("Tailscale conectado ({ip} • {dns})."),
                (Some(ip), None) => format!("Tailscale conectado ({ip})."),
                _ => "Tailscale conectado.".into(),
            }
        } else {
            format!(
                "Tailscale instalado, mas nao conectado (estado: {}).",
                backend_state.as_deref().unwrap_or("desconhecido")
            )
        };

        NetworkStatus {
            provider: "tailscale".into(),
            installed: true,
            connected,
            backend_state,
            ipv4,
            lan_ipv4,
            dns_name,
            suggested_https_url,
            suggested_lan_url,
            message,
        }
    }
}

impl NetworkProvider for TailscaleNetworkProvider {
    fn status(&self) -> NetworkStatus {
        let lan_ipv4 = detect_lan_ipv4();
        let suggested_lan_url = lan_ipv4.as_ref().map(|ip| format!("http://{ip}:3840"));

        let mut cmd = Command::new("tailscale");
        cmd.args(["status", "--json"]);

        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        match cmd.output() {
            Ok(output) if output.status.success() => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                Self::parse_status_json_with_lan(&stdout, lan_ipv4)
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                NetworkStatus {
                    provider: "tailscale".into(),
                    installed: true,
                    connected: false,
                    backend_state: None,
                    ipv4: None,
                    lan_ipv4,
                    dns_name: None,
                    suggested_https_url: None,
                    suggested_lan_url,
                    message: if stderr.is_empty() {
                        "Tailscale nao esta em execucao ou autenticado.".into()
                    } else {
                        format!("Tailscale indisponivel: {stderr}")
                    },
                }
            }
            Err(_) => {
                let lan_hint = lan_ipv4
                    .as_deref()
                    .map(|ip| format!(" IP local detectado: {ip}."))
                    .unwrap_or_default();
                NetworkStatus {
                    provider: "tailscale".into(),
                    installed: false,
                    connected: false,
                    backend_state: None,
                    ipv4: None,
                    lan_ipv4,
                    dns_name: None,
                    suggested_https_url: None,
                    suggested_lan_url,
                    message: format!(
                        "Tailscale nao encontrado no PATH (teste disponivel na rede local).{lan_hint}"
                    ),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_running_tailscale_status_json() {
        let sample = r#"{
            "BackendState": "Running",
            "Self": {
                "DNSName": "gamer-pc.tail1234.ts.net.",
                "TailscaleIPs": ["100.88.12.34", "fd7a:115c:a1e0::1"]
            }
        }"#;

        let status = TailscaleNetworkProvider::parse_status_json_with_lan(
            sample,
            Some("192.168.0.9".into()),
        );
        assert!(status.installed);
        assert!(status.connected);
        assert_eq!(status.ipv4.as_deref(), Some("100.88.12.34"));
        assert_eq!(status.lan_ipv4.as_deref(), Some("192.168.0.9"));
        assert_eq!(status.dns_name.as_deref(), Some("gamer-pc.tail1234.ts.net"));
        assert_eq!(
            status.suggested_https_url.as_deref(),
            Some("https://gamer-pc.tail1234.ts.net")
        );
        assert_eq!(
            status.suggested_lan_url.as_deref(),
            Some("http://192.168.0.9:3840")
        );
    }

    #[test]
    fn parses_stopped_tailscale_status_json() {
        let sample = r#"{ "BackendState": "Stopped", "Self": {} }"#;
        let status = TailscaleNetworkProvider::parse_status_json_with_lan(sample, None);
        assert!(status.installed);
        assert!(!status.connected);
        assert_eq!(status.backend_state.as_deref(), Some("Stopped"));
        assert_eq!(status.ipv4, None);
    }
}
