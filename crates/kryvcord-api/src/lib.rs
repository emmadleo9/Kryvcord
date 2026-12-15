//! Kryvcord plugin contract.
//!
//! One transport-independent event/verdict API shared by every layer:
//! the MITM proxy (REST + Gateway), the planned in-process GPUI hooks,
//! and future JS/WASM plugin runtimes.
//!
//! A plugin observes an [`Event`], may inspect/rewrite its JSON payload,
//! and answers with a [`Verdict`]. Plugins must declare a [`Permission`]
//! for every event kind they want to receive; the registry enforces it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Placeholder replacing any credential value visible to plugins.
pub const REDACTED_VALUE: &str = "[redacted]";

fn is_sensitive_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase().replace('-', "_");
    n == "authorization"
        || n == "cookie"
        || n == "set_cookie"
        || n == "proxy_authorization"
        || n == "password"
        || n == "passwd"
        || n == "secret"
        || n.ends_with("api_key")
        || n.ends_with("apikey")
        || n.contains("authorization")
        || n.contains("token")
        || n.contains("cookie")
        || n.contains("password")
        || n.contains("secret")
}

/// True for headers that must never reach a plugin (`Authorization`
/// carries the Discord user token).
pub fn is_sensitive_header(name: &str) -> bool {
    is_sensitive_name(name)
}

/// True for JSON object keys whose values are credentials (e.g. the
/// Gateway `IDENTIFY` `token` field).
pub fn is_sensitive_key(key: &str) -> bool {
    is_sensitive_name(key)
}

/// Replace sensitive header values with [`REDACTED_VALUE`], keeping names.
pub fn redact_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(k, v)| {
            if is_sensitive_header(k) {
                (k.clone(), REDACTED_VALUE.to_string())
            } else {
                (k.clone(), v.clone())
            }
        })
        .collect()
}

/// Recursively replace values under sensitive keys with
/// [`REDACTED_VALUE`]. Structure and non-sensitive values are preserved.
pub fn redacted_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| {
                    if is_sensitive_key(k) {
                        (k.clone(), Value::String(REDACTED_VALUE.to_string()))
                    } else {
                        (k.clone(), redacted_value(v))
                    }
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(redacted_value).collect()),
        other => other.clone(),
    }
}

/// Capability a plugin must declare to receive a given event kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    RestRequest,
    RestResponse,
    GatewayDispatch,
    GatewaySend,
    /// Reserved for the in-process UI layer (M3).
    UiAction,
}

impl Permission {
    pub fn for_kind(kind: EventKind) -> Permission {
        match kind {
            EventKind::RestRequest => Permission::RestRequest,
            EventKind::RestResponse => Permission::RestResponse,
            EventKind::GatewayDispatch => Permission::GatewayDispatch,
            EventKind::GatewaySend => Permission::GatewaySend,
            EventKind::UiAction => Permission::UiAction,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventKind {
    RestRequest,
    RestResponse,
    GatewayDispatch,
    GatewaySend,
    UiAction,
}

/// Static plugin description, shown in listings/settings UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// Stable machine id, kebab-case, e.g. `"clear-urls"`.
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub permissions: Vec<Permission>,
    pub enabled_by_default: bool,
}

impl Manifest {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        description: impl Into<String>,
        version: impl Into<String>,
        author: impl Into<String>,
        permissions: Vec<Permission>,
    ) -> Self {
        Manifest {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            version: version.into(),
            author: author.into(),
            permissions,
            enabled_by_default: false,
        }
    }

    pub fn enabled(mut self) -> Self {
        self.enabled_by_default = true;
        self
    }

    pub fn allows(&self, kind: EventKind) -> bool {
        let need = Permission::for_kind(kind);
        self.permissions.contains(&need)
    }
}

/// A single observable thing crossing the client boundary.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    RestRequest {
        method: String,
        /// Full URL for the request (`https://discord.com/api/v10/...`).
        url: String,
        headers: Vec<(String, String)>,
        /// Parsed JSON body, if the body was JSON.
        body: Option<Value>,
    },
    RestResponse {
        method: String,
        url: String,
        status: u16,
        body: Option<Value>,
    },
    /// Server → client gateway dispatch. `name` is the payload's `t` field
    /// (e.g. `MESSAGE_CREATE`), `payload` is the payload's `d` object.
    GatewayDispatch { name: String, payload: Value },
    /// Client → server gateway frame (whole JSON object).
    GatewaySend { payload: Value },
    /// Reserved for the in-process UI layer (settings toggles, commands).
    UiAction { action: String, payload: Value },
}

impl Event {
    pub fn kind(&self) -> EventKind {
        match self {
            Event::RestRequest { .. } => EventKind::RestRequest,
            Event::RestResponse { .. } => EventKind::RestResponse,
            Event::GatewayDispatch { .. } => EventKind::GatewayDispatch,
            Event::GatewaySend { .. } => EventKind::GatewaySend,
            Event::UiAction { .. } => EventKind::UiAction,
        }
    }

    /// The mutable JSON payload a plugin may rewrite via `Verdict::Changed`.
    pub fn payload(&self) -> Option<&Value> {
        match self {
            Event::RestRequest { body, .. } => body.as_ref(),
            Event::RestResponse { body, .. } => body.as_ref(),
            Event::GatewayDispatch { payload, .. } => Some(payload),
            Event::GatewaySend { payload } => Some(payload),
            Event::UiAction { payload, .. } => Some(payload),
        }
    }

    pub fn with_payload(mut self, value: Value) -> Event {
        match &mut self {
            Event::RestRequest { body, .. } => *body = Some(value),
            Event::RestResponse { body, .. } => *body = Some(value),
            Event::GatewayDispatch { payload, .. } => *payload = value,
            Event::GatewaySend { payload } => *payload = value,
            Event::UiAction { payload, .. } => *payload = value,
        }
        self
    }

    /// Convenience accessor for the `content` string of message payloads.
    pub fn content(&self) -> Option<&str> {
        self.payload()?.get("content")?.as_str()
    }

    /// Return this event with every credential a plugin could observe
    /// replaced by [`REDACTED_VALUE`]: sensitive request headers and
    /// values under sensitive JSON keys in any payload. Transports must
    /// dispatch only sanitized events; the registry re-sanitizes as
    /// defense in depth. Upstream forwarding uses the original bytes.
    pub fn sanitized(mut self) -> Event {
        match &mut self {
            Event::RestRequest {
                headers, body, ..
            } => {
                *headers = redact_headers(headers);
                if let Some(b) = body.as_mut() {
                    *b = redacted_value(b);
                }
            }
            Event::RestResponse { body, .. } => {
                if let Some(b) = body.as_mut() {
                    *b = redacted_value(b);
                }
            }
            Event::GatewayDispatch { payload, .. } | Event::GatewaySend { payload } => {
                *payload = redacted_value(payload);
            }
            Event::UiAction { payload, .. } => {
                *payload = redacted_value(payload);
            }
        }
        self
    }
}

/// What a plugin decided to do with an event.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Continue down the chain unchanged.
    Pass,
    /// Replace the event payload and continue down the chain.
    Changed(Value),
    /// Swallow the event entirely (REST requests are answered locally 204).
    Drop,
    /// Answer locally (REST only); nothing reaches the network.
    Reply { status: u16, body: Option<Value> },
}

/// Host services available to plugins, scoped to the calling plugin by the
/// registry (a plugin can only read/write its own settings/KV namespace).
pub trait Host: Send {
    /// User setting for this plugin (from the settings UI / config file).
    fn setting(&self, key: &str) -> Option<Value>;
    fn kv_get(&self, key: &str) -> Option<Value>;
    fn kv_set(&mut self, key: &str, value: Value);
    fn notify(&mut self, title: &str, body: &str);
    fn log(&mut self, message: &str);
}

/// A Kryvcord plugin. Implementors are typically plain structs with state;
/// `wants` lets a plugin subscribe to a subset of event kinds.
pub trait Plugin: Send {
    fn manifest(&self) -> &Manifest;
    fn wants(&self, kind: EventKind) -> bool {
        self.manifest().allows(kind)
    }
    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict;
    fn on_load(&mut self, _host: &mut dyn Host) {}
    fn on_unload(&mut self, _host: &mut dyn Host) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sensitive_headers_redacted_case_insensitive() {
        let headers = vec![
            ("Authorization".into(), "Bot SECRET".into()),
            ("x-discord-token".into(), "abc".into()),
            ("Cookie".into(), "session=xyz".into()),
            ("Content-Type".into(), "application/json".into()),
            ("X-Discord-Locale".into(), "en-US".into()),
        ];
        let out = redact_headers(&headers);
        assert_eq!(out[0], ("Authorization".into(), REDACTED_VALUE.into()));
        assert_eq!(out[1].1, REDACTED_VALUE);
        assert_eq!(out[2].1, REDACTED_VALUE);
        assert_eq!(out[3].1, "application/json");
        assert_eq!(out[4].1, "en-US");
        assert!(is_sensitive_header("PROXY-AUTHORIZATION"));
        assert!(!is_sensitive_header("User-Agent"));
    }

    #[test]
    fn sensitive_json_keys_redacted_recursively() {
        let v = json!({
            "op": 2,
            "d": {
                "token": "USER-TOKEN-VALUE",
                "nested": {"access_token": "AT", "content": "hello"},
                "arr": [{"password": "p"}, {"ok": 1}]
            }
        });
        let out = redacted_value(&v);
        let s = out.to_string();
        assert!(!s.contains("USER-TOKEN-VALUE"), "{s}");
        assert!(!s.contains("\"AT\""), "{s}");
        assert_eq!(out["d"]["token"], json!(REDACTED_VALUE));
        assert_eq!(out["d"]["nested"]["content"], json!("hello"));
        assert_eq!(out["d"]["arr"][0]["password"], json!(REDACTED_VALUE));
        assert_eq!(out["d"]["arr"][1]["ok"], json!(1));
        assert_eq!(out["op"], json!(2));
    }

    #[test]
    fn event_sanitized_covers_all_kinds() {
        let ev = Event::RestRequest {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            headers: vec![("Authorization".into(), "tok".into())],
            body: Some(json!({"refresh_token": "r", "content": "hi"})),
        }
        .sanitized();
        let Event::RestRequest { headers, body, .. } = ev else {
            panic!("kind preserved");
        };
        assert_eq!(headers[0].1, REDACTED_VALUE);
        assert_eq!(body.unwrap()["refresh_token"], json!(REDACTED_VALUE));

        let gw = Event::GatewaySend {
            payload: json!({"op": 2, "d": {"token": "t"}}),
        }
        .sanitized();
        assert_eq!(gw.payload().unwrap()["d"]["token"], json!(REDACTED_VALUE));

        let resp = Event::RestResponse {
            method: "POST".into(),
            url: "https://discord.com/api/v10/auth/login".into(),
            status: 200,
            body: Some(json!({"token": "t2"})),
        }
        .sanitized();
        assert_eq!(resp.payload().unwrap()["token"], json!(REDACTED_VALUE));
    }
}
