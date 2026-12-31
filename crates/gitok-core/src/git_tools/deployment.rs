//! Local deployment destinations only. Selecting a profile never starts a transfer.
use serde::{Deserialize, Serialize};
use std::{net::IpAddr, num::NonZeroU16};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    #[default]
    Sftp,
    Ftps,
    /// Only available by explicit selection. Never fall back to plain FTP.
    PlainFtp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Fields")]
pub struct Destination {
    name: String,
    transport: Transport,
    host: String,
    port: Option<NonZeroU16>,
    folder: String,
}

// The same validation applies after restarting the app. Do not accept a URL,
// credential fields or extra command-line arguments in a saved profile.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    name: String,
    transport: Transport,
    host: String,
    port: Option<NonZeroU16>,
    folder: String,
}

impl TryFrom<Fields> for Destination {
    type Error = &'static str;

    fn try_from(fields: Fields) -> Result<Self, Self::Error> {
        Self::new(
            &fields.name,
            fields.transport,
            &fields.host,
            fields.port,
            &fields.folder,
        )
    }
}

impl Destination {
    pub fn new(
        name: &str,
        transport: Transport,
        host: &str,
        port: Option<NonZeroU16>,
        folder: &str,
    ) -> Result<Self, &'static str> {
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err("Enter a deployment profile name.");
        }
        let host = match host.parse::<IpAddr>() {
            Ok(ip) => ip.to_string(),
            Err(_) if valid_domain(host) => host.to_ascii_lowercase(),
            _ => {
                return Err(
                    "Enter only a hostname or IP address. Keep credentials, port and folder separate.",
                );
            }
        };
        if !folder.starts_with('/')
            || folder.contains(['\\', '?', '#', '%'])
            || folder.chars().any(char::is_control)
            || folder.split('/').any(|part| matches!(part, "." | ".."))
        {
            return Err("Enter an absolute remote folder without traversal or URL parameters.");
        }
        Ok(Self {
            name: name.into(),
            transport,
            host,
            port,
            folder: folder.into(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn transport(&self) -> Transport {
        self.transport
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn port(&self) -> Option<NonZeroU16> {
        self.port
    }
    pub fn folder(&self) -> &str {
        &self.folder
    }
}

fn valid_domain(value: &str) -> bool {
    value.len() <= 253
        && value.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_sftp_and_round_trips_explicit_transport() {
        assert_eq!(Transport::default(), Transport::Sftp);
        for transport in [Transport::Sftp, Transport::Ftps, Transport::PlainFtp] {
            let profile = Destination::new(
                " Production ",
                transport,
                "Web.Example.org",
                NonZeroU16::new(2222),
                "/www/site assets",
            )
            .unwrap();
            assert_eq!(profile.host(), "web.example.org");
            assert_eq!(profile.name(), "Production");
            let saved = serde_json::to_vec(&profile).unwrap();
            assert_eq!(
                serde_json::from_slice::<Destination>(&saved).unwrap(),
                profile
            );
        }
    }

    #[test]
    fn rejects_embedded_credentials_and_ambiguous_folders_on_load() {
        let fields = serde_json::json!({"name":"Staging","transport":"sftp","folder":"/web","host":"example.org"});
        for (key, value) in [
            ("host", "sftp://user@host"),
            ("host", "user:secret@host"),
            ("host", "--option"),
            ("host", "server:22"),
            ("folder", "../outside"),
            ("folder", "/dir/../another"),
            ("folder", "/%2e%2e"),
            ("folder", "/dir?query"),
            ("password", "private"),
            ("transport", "unknown"),
        ] {
            let mut invalid = fields.clone();
            invalid[key] = value.into();
            assert!(serde_json::from_value::<Destination>(invalid).is_err());
        }
        let mut missing = fields;
        missing.as_object_mut().unwrap().remove("transport");
        assert!(serde_json::from_value::<Destination>(missing).is_err());
    }
}

mod credentials;
pub use credentials::Credentials;
mod plan;
mod remote;
pub use plan::Plan;
pub use remote::TransferError;
