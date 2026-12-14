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
        self.permissions.iter().any(|p| *p == need)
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
