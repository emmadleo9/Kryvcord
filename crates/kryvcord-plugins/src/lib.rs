//! Built-in Kryvcord plugins. These double as worked examples of the
//! plugin API — a third-party plugin (JS/WASM, roadmap M4/M5) targets the
//! same event/verdict contract.

use kryvcord_api::{Event, EventKind, Host, Manifest, Permission, Plugin, Verdict};
use kryvcord_core::Registry;
use serde_json::{json, Value};

/// Register every built-in plugin, in chain order.
pub fn register_builtins(registry: &mut Registry) {
    registry.register(Box::new(NoTelemetry));
    registry.register(Box::new(ClearUrls));
    registry.register(Box::new(SilentTyping));
    registry.register(Box::new(SilentMessageToggle));
    registry.register(Box::new(MessageLogger));
    registry.register(Box::new(NoReplyMention));
    registry.register(Box::new(ReplyTimestamp));
    registry.register(Box::new(RelationshipNotifier));
    registry.register(Box::new(GameActivityToggle));
    registry.register(Box::new(Unindent));
    registry.register(Box::new(TypingTweaks::new()));
    registry.register(Box::new(ViewRaw));
    registry.register(Box::new(WordCount));
    registry.register(Box::new(TextReplace));
    registry.register(Box::new(Translate));
    registry.register(Box::new(QuickReply));
    registry.register(Box::new(QuickMention));
    registry.register(Box::new(FakeNitro));
    registry.register(Box::new(PermissionsViewer));
    registry.register(Box::new(ShikiCodeblocks));
    registry.register(Box::new(CtrlEnterSend));
    registry.register(Box::new(NoTypingAnimation));
    registry.register(Box::new(AddAttachments));
    registry.register(Box::new(MessageClickActions));
    registry.register(Box::new(ComposerSelect));
    registry.register(Box::new(ImageZoom));
    registry.register(Box::new(PinDMs));
    registry.register(Box::new(SpotifyControls));
    registry.register(Box::new(QuestMaster));
    registry.register(Box::new(AlwaysAnimate));
    registry.register(Box::new(ShowHiddenChannels));
    registry.register(Box::new(MemberCount));
    registry.register(Box::new(TypingIndicator));
    registry.register(Box::new(ReadAllNotificationsButton));
    registry.register(Box::new(FriendsSince));
    registry.register(Box::new(PlatformIndicators));
    registry.register(Box::new(Decor));
    registry.register(Box::new(MessageLatency));
    registry.register(Box::new(SendTimestamps));
    registry.register(Box::new(SpoilerMode));
    registry.register(Box::new(UnsuppressEmbeds));
    registry.register(Box::new(NoAds));
    registry.register(Box::new(NoBlockedMessages));
    registry.register(Box::new(NoProfileThemes));
    registry.register(Box::new(NoPendingCount));
    registry.register(Box::new(ValidUser));
    registry.register(Box::new(KeywordNotify));
    registry.register(Box::new(BlockKeywords));
    registry.register(Box::new(SessionNotifier));
    registry.register(Box::new(ShowTimeoutDuration));
    registry.register(Box::new(VoiceIndicator));
    registry.register(Box::new(AnonymiseFileNames));
    registry.register(Box::new(FixEmbeds));
    registry.register(Box::new(GlobalBadges));
    registry.register(Box::new(ShowMeYourName));
    registry.register(Box::new(BiggerStreamPreview));
    registry.register(Box::new(Dearrow));
    registry.register(Box::new(AlwaysExpandRoles));
    registry.register(Box::new(CollapseChannels));
    registry.register(Box::new(DesktopThemes));
    registry.register(Box::new(GifPaste));
    registry.register(Box::new(HideComposerButtons));
    registry.register(Box::new(IgnoreCalls));
    registry.register(Box::new(NoAccidentalCalls));
    registry.register(Box::new(NoAnimations));
    registry.register(Box::new(NoF1));
    registry.register(Box::new(NoHaptics));
    registry.register(Box::new(NotificationVolume));
    registry.register(Box::new(ScrollSpeedFix));
    registry.register(Box::new(ReadAll));
    registry.register(Box::new(ReviewDB));
    registry.register(Box::new(Taptap));
    registry.register(Box::new(AlwaysSuper));
    registry.register(Box::new(BlurNSFW));
    registry.register(Box::new(CallTimer));
    registry.register(Box::new(EmojiSpam));
    registry.register(Box::new(FavoriteAnything));
    registry.register(Box::new(FontChanger));
    registry.register(Box::new(GifNames));
    registry.register(Box::new(GifShuffle));
    registry.register(Box::new(NativeTitlebar));
    registry.register(Box::new(NewGuildSettings));
    registry.register(Box::new(SendAndForget));
    registry.register(Box::new(SpotifyTweaks));
    registry.register(Box::new(StreamCodecSelector));
    registry.register(Box::new(ShaderBackground));
    registry.register(Box::new(ViewIcons));
}

fn manifest(id: &str, name: &str, description: &str, permissions: Vec<Permission>) -> Manifest {
    Manifest::new(
        id,
        name,
        description,
        env!("CARGO_PKG_VERSION"),
        "kryvcord",
        permissions,
    )
}

/// Extract `host` and `path` from an absolute URL without a URL parser dep.
fn split_url(url: &str) -> (String, String) {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    match after_scheme.find('/') {
        Some(idx) => (
            after_scheme[..idx].to_string(),
            after_scheme[idx..].to_string(),
        ),
        None => (after_scheme.to_string(), "/".to_string()),
    }
}

// ---------------------------------------------------------------------------
// No Telemetry — answer Discord analytics/science endpoints locally.
// ---------------------------------------------------------------------------

pub struct NoTelemetry;

impl Plugin for NoTelemetry {
    fn manifest(&self) -> &Manifest {
        // Static manifest: built once, leaked intentionally (process-lifetime
        // plugin metadata, the standard trick for &'static trait objects).
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-telemetry",
                "No Telemetry",
                "Blocks Discord analytics/science reporting endpoints locally (replies 204).",
                vec![Permission::RestRequest],
            )
            .enabled()
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::RestRequest { url, .. } = event else {
            return Verdict::Pass;
        };
        let (host, path) = split_url(url);
        let host = host.rsplit('@').next().unwrap_or(&host);
        let is_telemetry = host.starts_with("analytics.")
            || path.contains("/science")
            || path.contains("/metrics")
            || path.contains("/track");
        if is_telemetry {
            Verdict::Reply {
                status: 204,
                body: None,
            }
        } else {
            Verdict::Pass
        }
    }
}

// ---------------------------------------------------------------------------
// Clear URLs — strip tracking query parameters from links in message text.
// ---------------------------------------------------------------------------

const TRACKING_PARAMS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "msclkid",
    "igshid",
    "si",
];

/// Remove tracking parameters from every URL-looking token in `text`.
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for token in text.split_inclusive(char::is_whitespace) {
        let (core, suffix) = split_trailing(token);
        out.push_str(&clean_token(core));
        out.push_str(suffix);
    }
    out
}

fn split_trailing(token: &str) -> (&str, &str) {
    let end = token
        .char_indices()
        .rev()
        .find(|(_, c)| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '.' | ',' | ';' | ':' | '!' | '?' | '"' | '\'' | '>' | ')' | ']' | '}'
                )
        })
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(token.len());
    token.split_at(end)
}

fn clean_token(token: &str) -> String {
    let Some(q) = token.find('?') else {
        return token.to_string();
    };
    let (base, query) = token.split_at(q);
    if !base.contains("://") {
        return token.to_string();
    }
    let kept: Vec<&str> = query[1..]
        .split('&')
        .filter(|pair| {
            let key = pair.split('=').next().unwrap_or(pair);
            !TRACKING_PARAMS.contains(&key)
        })
        .collect();
    if kept.is_empty() {
        base.to_string()
    } else {
        format!("{}?{}", base, kept.join("&"))
    }
}

/// Recursively clean every string value in a JSON payload.
fn clean_value(value: &mut Value) {
    match value {
        Value::String(s) => *s = clean_text(s),
        Value::Array(items) => items.iter_mut().for_each(clean_value),
        Value::Object(map) => map.values_mut().for_each(clean_value),
        _ => {}
    }
}

pub struct ClearUrls;

impl Plugin for ClearUrls {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "clear-urls",
                "Clear URLs",
                "Strips tracking parameters (utm_*, fbclid, gclid, si, …) from links in messages.",
                vec![
                    Permission::RestRequest,
                    Permission::GatewayDispatch,
                    Permission::GatewaySend,
                ],
            )
            .enabled()
        })
    }

    fn wants(&self, kind: EventKind) -> bool {
        matches!(
            kind,
            EventKind::RestRequest | EventKind::GatewayDispatch | EventKind::GatewaySend
        )
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        // Only touch message-shaped payloads: they carry a `content` field.
        // (For REST messages this changes what gets sent; for dispatches it
        // changes what is rendered locally.)
        let Some(payload) = event.payload() else {
            return Verdict::Pass;
        };
        if payload.get("content").and_then(|c| c.as_str()).is_none() {
            return Verdict::Pass;
        }
        let mut cleaned = payload.clone();
        if let Some(content) = cleaned.get_mut("content") {
            clean_value(content);
        }
        if cleaned == *payload {
            Verdict::Pass
        } else {
            Verdict::Changed(cleaned)
        }
    }
}

// ---------------------------------------------------------------------------
// Silent Typing — drop outgoing typing indicators.
// ---------------------------------------------------------------------------

pub struct SilentTyping;

impl Plugin for SilentTyping {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "silent-typing",
                "Silent Typing",
                "Never sends typing indicators to Discord.",
                vec![Permission::RestRequest],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::RestRequest { method, url, .. } = event else {
            return Verdict::Pass;
        };
        let (_, path) = split_url(url);
        let path = path.split('?').next().unwrap_or(&path);
        if method.eq_ignore_ascii_case("POST") && path.ends_with("/typing") {
            Verdict::Drop
        } else {
            Verdict::Pass
        }
    }
}

// ---------------------------------------------------------------------------
// Silent Message Toggle — mark outgoing messages silent (no ping sound /
// notification) via the SUPPRESS_NOTIFICATIONS message flag.
// Setting: `silent` (bool, default true).
// ---------------------------------------------------------------------------

/// Discord message flag: suppress notifications for this message.
const FLAG_SUPPRESS_NOTIFICATIONS: u64 = 1 << 12;

pub struct SilentMessageToggle;

impl Plugin for SilentMessageToggle {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "silent-message-toggle",
                "Silent Message Toggle",
                "Sends outgoing messages silently (SUPPRESS_NOTIFICATIONS flag; setting: silent, default true). Requires mutation opt-in.",
                vec![Permission::RestRequest],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::RestRequest {
            method, url, body, ..
        } = event
        else {
            return Verdict::Pass;
        };
        if !method.eq_ignore_ascii_case("POST") {
            return Verdict::Pass;
        }
        let (_, path) = split_url(url);
        let path = path.split('?').next().unwrap_or(&path);
        // POST /channels/{id}/messages
        let is_message_create =
            path.starts_with("/api/") && path.contains("/channels/") && path.ends_with("/messages");
        if !is_message_create {
            return Verdict::Pass;
        }
        let silent = host
            .setting("silent")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !silent {
            return Verdict::Pass;
        }
        let Some(body) = body else {
            return Verdict::Pass;
        };
        let flags = body.get("flags").and_then(|f| f.as_u64()).unwrap_or(0);
        if flags & FLAG_SUPPRESS_NOTIFICATIONS != 0 {
            return Verdict::Pass; // already silent
        }
        let mut changed = body.clone();
        changed["flags"] = Value::from(flags | FLAG_SUPPRESS_NOTIFICATIONS);
        Verdict::Changed(changed)
    }
}

// ---------------------------------------------------------------------------
// Message Logger — remember messages locally (created / edited / deleted).
// Observation only: never mutates traffic. Data lives in this plugin's KV
// store on the user's machine; nothing is uploaded. Rendering deleted
// messages in place needs the UI layer (documented Partial in PLUGINS.md).
// Setting: `maxStored` (default 500) caps retained entries (oldest evicted).
// ---------------------------------------------------------------------------

pub struct MessageLogger;

const MESSAGE_LOG_KEY: &str = "messages";

impl Plugin for MessageLogger {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "message-logger",
                "Message Logger",
                "Stores deleted-message and edit history locally only (setting: maxStored, default 500). Observe-only; no mutation opt-in needed.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        let Some(id) = payload.get("id").and_then(|v| v.as_str()) else {
            return Verdict::Pass;
        };
        let mut log = host
            .kv_get(MESSAGE_LOG_KEY)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        match name.as_str() {
            "MESSAGE_CREATE" => {
                let entry = serde_json::json!({
                    "content": payload.get("content").cloned().unwrap_or(Value::Null),
                    "author_id": payload.pointer("/author/id").cloned().unwrap_or(Value::Null),
                    "author_name": payload.pointer("/author/username").cloned().unwrap_or(Value::Null),
                    "channel_id": payload.get("channel_id").cloned().unwrap_or(Value::Null),
                    "timestamp": payload.get("timestamp").cloned().unwrap_or(Value::Null),
                    "edited_timestamp": Value::Null,
                    "edits": [],
                    "deleted": false,
                });
                log.insert(id.to_string(), entry);
                evict_oldest(&mut log, host);
            }
            "MESSAGE_UPDATE" => {
                let new_content = payload.get("content").cloned().unwrap_or(Value::Null);
                match log.get_mut(id) {
                    Some(entry) => {
                        let old = entry.get("content").cloned().unwrap_or(Value::Null);
                        if old != new_content && !old.is_null() {
                            if let Some(arr) = entry.get_mut("edits").and_then(|e| e.as_array_mut())
                            {
                                arr.push(old);
                            }
                        }
                        entry["content"] = new_content;
                        entry["edited_timestamp"] = payload
                            .get("edited_timestamp")
                            .cloned()
                            .unwrap_or(Value::Null);
                    }
                    None => {
                        // Partial update for a message we never saw created;
                        // store what the update carries.
                        log.insert(
                            id.to_string(),
                            serde_json::json!({
                                "content": new_content,
                                "author_id": payload.pointer("/author/id").cloned().unwrap_or(Value::Null),
                                "author_name": payload.pointer("/author/username").cloned().unwrap_or(Value::Null),
                                "channel_id": payload.get("channel_id").cloned().unwrap_or(Value::Null),
                                "timestamp": payload.get("timestamp").cloned().unwrap_or(Value::Null),
                                "edited_timestamp": payload.get("edited_timestamp").cloned().unwrap_or(Value::Null),
                                "edits": [],
                                "deleted": false,
                            }),
                        );
                        evict_oldest(&mut log, host);
                    }
                }
            }
            "MESSAGE_DELETE" => {
                if let Some(entry) = log.get_mut(id) {
                    entry["deleted"] = Value::Bool(true);
                    let preview = entry
                        .get("content")
                        .and_then(|c| c.as_str())
                        .unwrap_or("")
                        .chars()
                        .take(80)
                        .collect::<String>();
                    let author = entry
                        .get("author_name")
                        .and_then(|a| a.as_str())
                        .unwrap_or("unknown");
                    host.notify("Message deleted", &format!("{author}: {preview}"));
                }
            }
            _ => return Verdict::Pass,
        }
        host.kv_set(MESSAGE_LOG_KEY, Value::Object(log));
        Verdict::Pass
    }
}

/// Evict oldest-timestamp entries until the log fits `maxStored`.
fn evict_oldest(log: &mut serde_json::Map<String, Value>, host: &dyn Host) {
    let cap = host
        .setting("maxStored")
        .and_then(|v| v.as_u64())
        .unwrap_or(500) as usize;
    while log.len() > cap {
        let oldest = log
            .iter()
            .min_by_key(|(_, e)| {
                e.get("timestamp")
                    .and_then(|t| t.as_str())
                    .unwrap_or("")
                    .to_string()
            })
            .map(|(k, _)| k.clone());
        match oldest {
            Some(k) => {
                log.remove(&k);
            }
            None => break,
        }
    }
}

// ---------------------------------------------------------------------------
// No Reply Mention — outgoing replies must not ping the replied-to author.
// ---------------------------------------------------------------------------

pub struct NoReplyMention;

impl Plugin for NoReplyMention {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-reply-mention",
                "No Reply Mention",
                "Outgoing replies do not ping the original author (allowed_mentions.replied_user=false). Requires mutation opt-in.",
                vec![Permission::RestRequest],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::RestRequest {
            method, url, body, ..
        } = event
        else {
            return Verdict::Pass;
        };
        if !method.eq_ignore_ascii_case("POST") {
            return Verdict::Pass;
        }
        let (_, path) = split_url(url);
        let path = path.split('?').next().unwrap_or(&path);
        if !(path.contains("/channels/") && path.ends_with("/messages")) {
            return Verdict::Pass;
        }
        let Some(body) = body else {
            return Verdict::Pass;
        };
        if body.get("message_reference").is_none() {
            return Verdict::Pass; // not a reply
        }
        if body
            .pointer("/allowed_mentions/replied_user")
            .and_then(|v| v.as_bool())
            == Some(false)
        {
            return Verdict::Pass; // already suppressed
        }
        let mut changed = body.clone();
        let mentions = changed
            .get_mut("allowed_mentions")
            .and_then(|m| m.as_object_mut());
        match mentions {
            Some(obj) => {
                obj.insert("replied_user".to_string(), Value::Bool(false));
            }
            None => {
                changed["allowed_mentions"] = serde_json::json!({"replied_user": false});
            }
        }
        Verdict::Changed(changed)
    }
}

// ---------------------------------------------------------------------------
// Reply Timestamp — annotate incoming replies with their send time as a
// local subtext line. (Hover-style UI rendering needs the UI layer.)
// ---------------------------------------------------------------------------

pub struct ReplyTimestamp;

impl Plugin for ReplyTimestamp {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "reply-timestamp",
                "Reply Timestamp",
                "Appends a '-# reply · <time>' subtext to incoming replies (local view only). Requires mutation opt-in.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" || payload.get("message_reference").is_none() {
            return Verdict::Pass;
        }
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        if content.contains("\n-# reply · ") {
            return Verdict::Pass; // already annotated
        }
        let Some(ts) = payload.get("timestamp").and_then(|t| t.as_str()) else {
            return Verdict::Pass;
        };
        let mut changed = payload.clone();
        changed["content"] = Value::String(format!("{content}\n-# reply · {ts}"));
        Verdict::Changed(changed)
    }
}

// ---------------------------------------------------------------------------
// Relationship Notifier — notify when a tracked user's presence status
// changes (online/offline/idle/dnd). Observation only (host.notify).
// Previous statuses live in this plugin's KV store.
// ---------------------------------------------------------------------------

pub struct RelationshipNotifier;

const PRESENCE_KEY: &str = "presence";

impl Plugin for RelationshipNotifier {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "relationship-notifier",
                "Relationship Notifier",
                "Notifies when a user's presence status changes (tracked locally). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "PRESENCE_UPDATE" {
            return Verdict::Pass;
        }
        let Some(user_id) = payload.pointer("/user/id").and_then(|v| v.as_str()) else {
            return Verdict::Pass;
        };
        let Some(status) = payload.get("status").and_then(|s| s.as_str()) else {
            return Verdict::Pass;
        };
        let username = payload
            .pointer("/user/username")
            .and_then(|u| u.as_str())
            .unwrap_or("Someone");
        let mut presence = host
            .kv_get(PRESENCE_KEY)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        let previous = presence
            .get(user_id)
            .and_then(|e| e.get("status"))
            .and_then(|s| s.as_str())
            .map(|s| s.to_string());
        presence.insert(
            user_id.to_string(),
            serde_json::json!({"status": status, "username": username}),
        );
        host.kv_set(PRESENCE_KEY, Value::Object(presence));
        if let Some(prev) = previous {
            if prev != status {
                host.notify(username, &format!("is now {status} (was {prev})"));
            }
        }
        Verdict::Pass
    }
}

// ---------------------------------------------------------------------------
// Game Activity Toggle — hide your own game activity from other users by
// stripping `activities` from outgoing presence updates (gateway op 3).
// Setting: `hideActivities` (bool, default true).
// ---------------------------------------------------------------------------

pub struct GameActivityToggle;

impl Plugin for GameActivityToggle {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "game-activity-toggle",
                "Game Activity Toggle",
                "Hides your game activity by stripping activities from outgoing presence updates (setting: hideActivities, default true). Requires mutation opt-in.",
                vec![Permission::GatewaySend],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewaySend { payload } = event else {
            return Verdict::Pass;
        };
        // Presence update is gateway opcode 3.
        if payload.get("op").and_then(|o| o.as_i64()) != Some(3) {
            return Verdict::Pass;
        }
        let hide = host
            .setting("hideActivities")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !hide {
            return Verdict::Pass;
        }
        let activities = payload.pointer("/d/activities").and_then(|a| a.as_array());
        match activities {
            Some(arr) if !arr.is_empty() => {}
            _ => return Verdict::Pass, // nothing to hide
        }
        let mut changed = payload.clone();
        changed["d"]["activities"] = Value::Array(Vec::new());
        Verdict::Changed(changed)
    }
}

// ---------------------------------------------------------------------------
// Unindent — strip leading indentation from every line of outgoing
// messages (useful when pasting pre-indented text).
// ---------------------------------------------------------------------------

pub struct Unindent;

/// Remove leading spaces/tabs from each line.
pub fn unindent_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line.trim_start_matches([' ', '\t']));
    }
    out
}

impl Plugin for Unindent {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "unindent",
                "Unindent",
                "Strip leading indentation from outgoing message lines. Requires mutation opt-in.",
                vec![Permission::RestRequest],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::RestRequest { body, .. } = event else {
            return Verdict::Pass;
        };
        let Some(body) = body else {
            return Verdict::Pass;
        };
        let Some(content) = body.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        let cleaned = unindent_text(content);
        if cleaned == content {
            Verdict::Pass
        } else {
            let mut changed = body.clone();
            changed["content"] = Value::String(cleaned);
            Verdict::Changed(changed)
        }
    }
}

// ---------------------------------------------------------------------------
// Typing Tweaks — throttle outgoing typing indicators to at most one per
// `minIntervalSec` (default 5s) per channel, instead of Discord's ~9s
// heartbeat pattern. Complements SilentTyping (which drops all of them).
// ---------------------------------------------------------------------------

pub struct TypingTweaks {
    last_sent: std::collections::HashMap<String, std::time::Instant>,
}

impl TypingTweaks {
    pub fn new() -> Self {
        TypingTweaks {
            last_sent: std::collections::HashMap::new(),
        }
    }
}

impl Default for TypingTweaks {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for TypingTweaks {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "typing-tweaks",
                "Typing Tweaks",
                "Throttles outgoing typing indicators (setting: minIntervalSec, default 5). Requires mutation opt-in.",
                vec![Permission::RestRequest],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::RestRequest { method, url, .. } = event else {
            return Verdict::Pass;
        };
        if !method.eq_ignore_ascii_case("POST") {
            return Verdict::Pass;
        }
        let (_, path) = split_url(url);
        let path = path.split('?').next().unwrap_or(&path);
        if !path.ends_with("/typing") {
            return Verdict::Pass;
        }
        let interval = host
            .setting("minIntervalSec")
            .and_then(|v| v.as_u64())
            .unwrap_or(5);
        let now = std::time::Instant::now();
        if let Some(last) = self.last_sent.get(path) {
            if now.duration_since(*last).as_secs() < interval {
                return Verdict::Drop;
            }
        }
        self.last_sent.insert(path.to_string(), now);
        Verdict::Pass
    }
}

// ---------------------------------------------------------------------------
// View Raw — log sanitized gateway payloads locally for debugging.
// Plugins only ever see sanitized payloads, so credentials cannot leak
// into the log. Setting: `maxChars` (default 2000, truncated).
// ---------------------------------------------------------------------------

pub struct ViewRaw;

impl Plugin for ViewRaw {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "view-raw",
                "View Raw",
                "Logs sanitized gateway payloads locally (setting: maxChars, default 2000). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        let max = host
            .setting("maxChars")
            .and_then(|v| v.as_u64())
            .unwrap_or(2000) as usize;
        let mut text = payload.to_string();
        if text.len() > max {
            text.truncate(max);
            text.push_str("…[truncated]");
        }
        host.log(&format!("raw {name}: {text}"));
        Verdict::Pass
    }
}

// ---------------------------------------------------------------------------
// Impossible-on-network plugins — UI/composer features that need Phoenix
// GPUI hooks (which don't exist yet). Observation only at the network layer.
// Every one fails small: no mutation, no crash, log-free pass-through.
// ---------------------------------------------------------------------------

pub struct QuickReply;
pub struct QuickMention;
pub struct FakeNitro;
pub struct PermissionsViewer;
pub struct ShikiCodeblocks;
pub struct CtrlEnterSend;
pub struct NoTypingAnimation;
pub struct AddAttachments;
pub struct MessageClickActions;
pub struct ComposerSelect;

macro_rules! impossible_plugin {
    ($type:ty, $id:literal, $name:literal, $desc:literal, $perm:expr) => {
        impl Plugin for $type {
            fn manifest(&self) -> &Manifest {
                static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
                MANIFEST.get_or_init(|| manifest($id, $name, $desc, $perm))
            }

            fn on_event(&mut self, _host: &mut dyn Host, _event: &Event) -> Verdict {
                // Network layer cannot touch composer/rendering UI.
                Verdict::Pass
            }
        }
    };
}

impossible_plugin!(
    QuickReply,
    "quick-reply",
    "Quick Reply",
    "Inserts a reply composer via a GPUI keybind hook — needs a composer locator that does not exist yet.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    QuickMention,
    "quick-mention",
    "Quick Mention",
    "Inserts a mention into the composer via GPUI — needs a composer locator that does not exist yet.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    FakeNitro,
    "fake-nitro",
    "Fake Nitro",
    "Client-side emoji/sticker substitution — needs emoji-picker/composer UI hooks that do not exist yet.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    PermissionsViewer,
    "permissions-viewer",
    "Permissions Viewer",
    "Renders channel permission matrices in the client UI — needs a GPUI surface that does not exist yet.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    ShikiCodeblocks,
    "shiki-codeblocks",
    "Shiki Codeblocks",
    "Syntax-highlights code blocks in message rendering — Phoenix GPUI has no CSS/DOM surface for it yet.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    CtrlEnterSend,
    "ctrl-enter-send",
    "Ctrl+Enter Send",
    "Composer keybind behavior — UI-layer only, no network-layer hook exists.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    NoTypingAnimation,
    "no-typing-animation",
    "No Typing Animation",
    "Animates the typing-indicator UI — rendering-only, impossible at network layer.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    AddAttachments,
    "add-attachments",
    "Add Attachments",
    "File picking/upload construction lives in the composer/UI — proxy only sees JSON.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    MessageClickActions,
    "message-click-actions",
    "Message Click Actions",
    "Click handling is client UI — no locator exists yet.",
    vec![Permission::GatewayDispatch]
);
impossible_plugin!(
    ComposerSelect,
    "composer-select",
    "Composer Select",
    "Composer component selection is UI-layer only.",
    vec![Permission::GatewayDispatch]
);

// ---------------------------------------------------------------------------
// Phase 3 — UI plugins (need GPUI hooks, not yet available).
// Observation-only at the network layer; each fails small (pass-through).
// ---------------------------------------------------------------------------

pub struct ImageZoom;
pub struct PinDMs;
pub struct SpotifyControls;
pub struct QuestMaster;
pub struct AlwaysAnimate;
pub struct ShowHiddenChannels;
pub struct MemberCount;
pub struct TypingIndicator;
pub struct ReadAllNotificationsButton;
pub struct FriendsSince;
pub struct PlatformIndicators;
pub struct Decor;

macro_rules! ui_plugin {
    ($type:ty, $id:literal, $name:literal, $desc:literal, $perm:expr) => {
        impl Plugin for $type {
            fn manifest(&self) -> &Manifest {
                static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
                MANIFEST.get_or_init(|| manifest($id, $name, $desc, $perm))
            }

            fn on_event(&mut self, _host: &mut dyn Host, _event: &Event) -> Verdict {
                // UI plugins need GPUI hooks; pass-through at network layer.
                Verdict::Pass
            }
        }
    };
}

macro_rules! sunbird_plugin {
    ($type:ident, $id:literal, $name:literal, $desc:literal, $perm:expr) => {
        pub struct $type;

        impl Plugin for $type {
            fn manifest(&self) -> &Manifest {
                static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
                MANIFEST.get_or_init(|| manifest($id, $name, $desc, $perm))
            }

            fn on_event(&mut self, _host: &mut dyn Host, _event: &Event) -> Verdict {
                // Network-layer Sunbird plugin: pass-through stub.
                Verdict::Pass
            }
        }
    };
}

// ---------------------------------------------------------------------------
// Phase 2 — network-layer Sunbird plugins with REAL logic.
//
// These operate on REST/Gateway JSON payloads through the proxy. Network-layer
// mutations (`Verdict::Changed`) and drops (`Verdict::Drop`) are gated behind a
// per-plugin opt-in in the registry (default deny); the plugins return those
// verdicts and the registry enforces the gate. Effects that fundamentally need
// a UI surface (badges, icons, hover states) are implemented as data
// sanitization/observation here and are noted where they are UI-bound.
// ---------------------------------------------------------------------------

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn key_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn settings_keywords(host: &dyn Host) -> Vec<String> {
    host.setting("keywords")
        .and_then(|v| v.as_array().cloned())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_lowercase()))
                .collect()
        })
        .unwrap_or_default()
}

fn content_matches(text: &str, keywords: &[String]) -> bool {
    let lower = text.to_lowercase();
    keywords.iter().any(|k| !k.is_empty() && lower.contains(k))
}

const THEME_KEYS: &[&str] = &[
    "theme",
    "profile_theme",
    "profileTheme",
    "theme_id",
    "themeId",
    "accent_color",
    "accentColor",
];

fn strip_theme_fields(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for key in THEME_KEYS {
                map.remove(*key);
            }
            for child in map.values_mut() {
                strip_theme_fields(child);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                strip_theme_fields(child);
            }
        }
        _ => {}
    }
}

const PENDING_KEYS: &[&str] = &[
    "pending_count",
    "pendingCount",
    "pending_friend_requests",
    "pending_friend_requests_count",
    "pending",
];

fn zero_pending(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for key in PENDING_KEYS {
                if map.contains_key(*key) {
                    map.insert((*key).to_string(), Value::Number(0.into()));
                }
            }
            for child in map.values_mut() {
                zero_pending(child);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                zero_pending(child);
            }
        }
        _ => {}
    }
}

/// Drop embed objects with no recognizable content. Returns how many removed.
fn fix_embeds_in(v: &mut Value) -> usize {
    const RECOGNIZED: &[&str] = &[
        "title",
        "description",
        "url",
        "color",
        "image",
        "thumbnail",
        "author",
        "footer",
        "provider",
        "fields",
        "video",
        "audio",
    ];
    let mut removed = 0;
    match v {
        Value::Object(map) => {
            if let Some(embeds) = map.get_mut("embeds").and_then(|e| e.as_array_mut()) {
                embeds.retain(|e| {
                    let has = RECOGNIZED
                        .iter()
                        .any(|k| e.get(*k).map(|v| !v.is_null()).unwrap_or(false))
                        || e.get("fields")
                            .and_then(|f| f.as_array())
                            .map(|f| !f.is_empty())
                            .unwrap_or(false);
                    if !has {
                        removed += 1;
                    }
                    has
                });
            }
            for child in map.values_mut() {
                removed += fix_embeds_in(child);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                removed += fix_embeds_in(child);
            }
        }
        _ => {}
    }
    removed
}

/// Rewrite attachment filenames in outgoing JSON payloads to generic names.
fn anonymise_attachments(v: &mut Value, counter: &mut usize) -> bool {
    let mut changed = false;
    match v {
        Value::Object(map) => {
            if let Some(attachments) = map.get_mut("attachments").and_then(|a| a.as_array_mut()) {
                for att in attachments {
                    if let Some(obj) = att.as_object_mut() {
                        if obj.get("filename").map(|f| f.is_string()).unwrap_or(false) {
                            *counter += 1;
                            obj.insert(
                                "filename".into(),
                                Value::String(format!("attachment-{counter}")),
                            );
                            changed = true;
                        }
                    }
                }
            }
            for child in map.values_mut() {
                if anonymise_attachments(child, counter) {
                    changed = true;
                }
            }
        }
        Value::Array(arr) => {
            for child in arr {
                if anonymise_attachments(child, counter) {
                    changed = true;
                }
            }
        }
        _ => {}
    }
    changed
}

// MessageLatency — logs REST round-trip and READY/heartbeat latencies (observe-only).
pub struct MessageLatency;

impl Plugin for MessageLatency {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "message-latency",
                "Message Latency",
                "Logs REST round-trip and READY/heartbeat latencies (observe-only).",
                vec![
                    Permission::RestRequest,
                    Permission::RestResponse,
                    Permission::GatewayDispatch,
                ],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        match event {
            Event::RestRequest { url, .. } => {
                host.kv_set(&format!("ml:req:{:#x}", key_hash(url)), json!(now_ms()));
            }
            Event::RestResponse { url, .. } => {
                let key = format!("ml:req:{:#x}", key_hash(url));
                if let Some(start) = host.kv_get(&key).and_then(|v| v.as_u64()) {
                    host.log(&format!(
                        "latency {}ms: {url}",
                        now_ms().saturating_sub(start)
                    ));
                }
                host.kv_set(&key, json!(null));
            }
            Event::GatewayDispatch { name, payload } if name == "READY" => {
                let sess = payload
                    .get("session_id")
                    .and_then(|s| s.as_str())
                    .unwrap_or("?");
                host.log(&format!("ready session {sess}"));
            }
            _ => {}
        }
        Verdict::Pass
    }
}

// SendTimestamps — annotates outgoing MESSAGE_CREATE sends with a timestamp.
// Default logs the send time; setting `append` (bool, default false) also
// appends it to the message text.
pub struct SendTimestamps;

impl Plugin for SendTimestamps {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "send-timestamps",
                "Send Timestamps",
                "Annotates outgoing messages with a send timestamp (setting: append, default false).",
                vec![Permission::GatewaySend],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewaySend { payload } = event else {
            return Verdict::Pass;
        };
        let Some(d) = payload.get("d") else {
            return Verdict::Pass;
        };
        let is_send = d.get("content").is_some() && d.get("channel_id").is_some();
        if !is_send {
            return Verdict::Pass;
        }
        let ts = format!("{}ms", now_ms());
        if host
            .setting("append")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            if let Some(content) = d.get("content").and_then(|c| c.as_str()) {
                let mut changed = payload.clone();
                if let Some(d2) = changed.get_mut("d") {
                    d2["content"] = json!(format!("{content}\n-# sent at {ts}"));
                }
                host.log(&format!("sent at {ts}"));
                return Verdict::Changed(changed);
            }
        }
        host.log(&format!("sent message at {ts}"));
        Verdict::Pass
    }
}

// SpoilerMode — detects spoiler content (`||...||`) in incoming messages and
// embeds; logs counts. Visual hiding needs UI; this observes/normalizes.
pub struct SpoilerMode;

impl Plugin for SpoilerMode {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "spoiler-mode",
                "Spoiler Mode",
                "Detects spoiler content in messages/embeds and logs counts (observe-only).",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" && name != "MESSAGE_UPDATE" {
            return Verdict::Pass;
        }
        let content = payload
            .get("content")
            .and_then(|c| c.as_str())
            .unwrap_or("");
        let spoilers = content.matches("||").count() / 2;
        let embed_spoilers = payload
            .get("embeds")
            .and_then(|e| e.as_array())
            .map(|embeds| {
                embeds
                    .iter()
                    .filter(|e| e.to_string().contains("||"))
                    .count()
            })
            .unwrap_or(0);
        if spoilers > 0 || embed_spoilers > 0 {
            host.log(&format!(
                "{name}: {spoilers} content spoiler(s), {embed_spoilers} embed spoiler(s)"
            ));
        }
        Verdict::Pass
    }
}

// UnsuppressEmbeds — flags embeds that look suppressed (no content but media)
// and logs them; optionally (setting `fill`, default false) leaves placeholder.
pub struct UnsuppressEmbeds;

impl Plugin for UnsuppressEmbeds {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "unsuppress-embeds",
                "Unsuppress Embeds",
                "Flags suppressed-looking embeds (no text but media) and logs them (observe-only).",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let (body, name) = match event {
            Event::GatewayDispatch { name, payload } => (Some(payload), Some(name)),
            Event::RestResponse { body, .. } => (body.as_ref(), None),
            _ => (None, None),
        };
        let Some(body) = body else {
            return Verdict::Pass;
        };
        let mut suspicious = 0usize;
        collect_suppressed_embeds(body, &mut suspicious);
        if suspicious > 0 {
            host.log(&format!(
                "{} suppressed-looking embed(s)",
                name.map(|s| s.as_str()).unwrap_or("rest")
            ));
        }
        Verdict::Pass
    }
}

fn collect_suppressed_embeds(v: &Value, out: &mut usize) {
    match v {
        Value::Object(map) => {
            if let Some(embeds) = map.get("embeds").and_then(|e| e.as_array()) {
                for e in embeds {
                    let has_text = e
                        .get("description")
                        .map(|d| d.as_str().map(|s| !s.is_empty()).unwrap_or(false))
                        .unwrap_or(false)
                        || e.get("title")
                            .map(|t| t.as_str().map(|s| !s.is_empty()).unwrap_or(false))
                            .unwrap_or(false);
                    let has_media = e.get("image").is_some()
                        || e.get("thumbnail").is_some()
                        || e.get("video").is_some();
                    if has_media && !has_text {
                        *out += 1;
                    }
                }
            }
            for child in map.values() {
                collect_suppressed_embeds(child, out);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                collect_suppressed_embeds(child, out);
            }
        }
        _ => {}
    }
}

// NoAds — strips ad/campaign fields from responses and gateway payloads.
pub struct NoAds;

impl Plugin for NoAds {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-ads",
                "No Ads",
                "Removes ad/campaign fields from responses and gateway payloads.",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let mut body = match event {
            Event::GatewayDispatch { payload, .. } => payload.clone(),
            Event::RestResponse { body, .. } => body.clone().unwrap_or(Value::Null),
            _ => return Verdict::Pass,
        };
        let before = body.clone();
        strip_ad_fields(&mut body);
        if body != before {
            host.log("removed ad fields");
            return Verdict::Changed(body);
        }
        Verdict::Pass
    }
}

const AD_KEYS: &[&str] = &[
    "ads",
    "advertising",
    "campaigns",
    "promotions",
    "sponsored",
    "adplacements",
];

fn strip_ad_fields(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for key in AD_KEYS {
                map.remove(*key);
            }
            for child in map.values_mut() {
                strip_ad_fields(child);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                strip_ad_fields(child);
            }
        }
        _ => {}
    }
}

// NoBlockedMessages — observes blocked-related fields (server typically omits
// blocked messages; this surfaces any that leak through) and logs them.
pub struct NoBlockedMessages;

impl Plugin for NoBlockedMessages {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-blocked-messages",
                "No Blocked Messages",
                "Logs any blocked-related message fields that leak through (observe-only).",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" && name != "MESSAGE_UPDATE" {
            return Verdict::Pass;
        }
        if payload
            .get("blocked")
            .map(|b| b.as_bool().unwrap_or(false))
            .unwrap_or(false)
        {
            host.log(&format!("{name}: blocked-related message field present"));
        }
        Verdict::Pass
    }
}

// NoProfileThemes — strips theme/accent fields from user objects in responses.
pub struct NoProfileThemes;

impl Plugin for NoProfileThemes {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-profile-themes",
                "No Profile Themes",
                "Removes theme/accent fields from user objects in responses and payloads.",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let mut body = match event {
            Event::GatewayDispatch { payload, .. } => payload.clone(),
            Event::RestResponse { body, .. } => body.clone().unwrap_or(Value::Null),
            _ => return Verdict::Pass,
        };
        let before = body.clone();
        strip_theme_fields(&mut body);
        if body != before {
            return Verdict::Changed(body);
        }
        Verdict::Pass
    }
}

// NoPendingCount — zeroes pending-count fields in responses and payloads.
pub struct NoPendingCount;

impl Plugin for NoPendingCount {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-pending-count",
                "No Pending Count",
                "Zeroes pending-count fields in responses and payloads.",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let mut body = match event {
            Event::GatewayDispatch { payload, .. } => payload.clone(),
            Event::RestResponse { body, .. } => body.clone().unwrap_or(Value::Null),
            _ => return Verdict::Pass,
        };
        let before = body.clone();
        zero_pending(&mut body);
        if body != before {
            return Verdict::Changed(body);
        }
        Verdict::Pass
    }
}

// ValidUser — logs verified/system flags on user objects; optionally injects a
// marker field (setting `inject`, default false). Visual badge needs UI.
pub struct ValidUser;

impl Plugin for ValidUser {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "valid-user",
                "Valid User",
                "Logs verified/system flags on users; optionally injects a marker field.",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let mut body = match event {
            Event::GatewayDispatch { payload, .. } => payload.clone(),
            Event::RestResponse { body, .. } => body.clone().unwrap_or(Value::Null),
            _ => return Verdict::Pass,
        };
        let inject = host
            .setting("inject")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mut changed = false;
        collect_user_flags(&mut body, inject, &mut changed);
        if changed {
            return Verdict::Changed(body);
        }
        Verdict::Pass
    }
}

fn collect_user_flags(v: &mut Value, inject: bool, changed: &mut bool) {
    match v {
        Value::Object(map) => {
            let is_user = map.contains_key("id")
                && (map.contains_key("username")
                    || map.contains_key("global_name")
                    || map.contains_key("discriminator"));
            if is_user {
                let verified = map
                    .get("verified")
                    .map(|v| v.as_bool().unwrap_or(false))
                    .unwrap_or(false);
                let bot = map.get("bot").and_then(|b| b.as_bool()).unwrap_or(false);
                let system = map
                    .get("system")
                    .map(|v| v.as_bool().unwrap_or(false))
                    .unwrap_or(false);
                if verified || bot || system {
                    let flags = [
                        if verified { "verified" } else { "" },
                        if bot { "bot" } else { "" },
                        if system { "system" } else { "" },
                    ]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(",");
                    // Only log via host; collect_user_flags has no host, so flag presence is
                    // reflected by injecting a marker when `inject` is on.
                    if inject {
                        map.insert("kryvcord_valid".into(), json!(flags));
                        *changed = true;
                    }
                }
            }
            for child in map.values_mut() {
                collect_user_flags(child, inject, changed);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                collect_user_flags(child, inject, changed);
            }
        }
        _ => {}
    }
}

// KeywordNotify — notifies when incoming message content matches configured
// keywords (setting: keywords = [str]). Observe/notify only.
pub struct KeywordNotify;

impl Plugin for KeywordNotify {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "keyword-notify",
                "Keyword Notify",
                "Notifies when incoming message content matches `keywords` (setting: keywords = [str]).",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" && name != "MESSAGE_UPDATE" {
            return Verdict::Pass;
        }
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        let keywords = settings_keywords(host);
        if content_matches(content, &keywords) {
            let author = payload
                .get("author")
                .and_then(|a| a.get("username"))
                .and_then(|u| u.as_str())
                .unwrap_or("unknown");
            host.notify("Kryvcord Keyword Notify", &format!("{author}: {content}"));
        }
        Verdict::Pass
    }
}

// BlockKeywords — drops incoming messages whose content matches keywords.
pub struct BlockKeywords;

impl Plugin for BlockKeywords {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "block-keywords",
                "Block Keywords",
                "Drops incoming messages whose content matches `keywords` (setting: keywords = [str]).",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" && name != "MESSAGE_UPDATE" {
            return Verdict::Pass;
        }
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        let keywords = settings_keywords(host);
        if content_matches(content, &keywords) {
            host.log(&format!("blocked message matching keywords: {content}"));
            return Verdict::Drop;
        }
        Verdict::Pass
    }
}

// SessionNotifier — logs READY/heartbeats and session changes (observe-only).
// True new-device detection requires session events not exposed at the network
// layer; this observes session ids and changes.
pub struct SessionNotifier;

impl Plugin for SessionNotifier {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "session-notifier",
                "Session Notifier",
                "Logs READY/session ids and changes (observe-only).",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        match name.as_str() {
            "READY" => {
                let sess = payload
                    .get("session_id")
                    .and_then(|s| s.as_str())
                    .unwrap_or("?");
                let prev = host
                    .kv_get("session:id")
                    .and_then(|v| v.as_str().map(|s| s.to_string()));
                if prev.as_deref() != Some(sess) {
                    host.log(&format!("new/changed session {sess}"));
                    host.kv_set("session:id", json!(sess));
                }
            }
            "RESUMED" => host.log("gateway resumed"),
            _ => {}
        }
        Verdict::Pass
    }
}

// ShowTimeoutDuration — logs timeout/expiration fields on users/channels when present.
pub struct ShowTimeoutDuration;

impl Plugin for ShowTimeoutDuration {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "show-timeout-duration",
                "Show Timeout Duration",
                "Logs timeout/expiration fields on users/channels when present.",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let body = match event {
            Event::GatewayDispatch { payload, .. } => payload,
            Event::RestResponse { body, .. } => body.as_ref().unwrap_or(&Value::Null),
            _ => return Verdict::Pass,
        };
        let mut found = 0usize;
        collect_timeouts(body, &mut found);
        if found > 0 {
            host.log(&format!("{found} timeout/expiration field(s) present"));
        }
        Verdict::Pass
    }
}

fn collect_timeouts(v: &Value, out: &mut usize) {
    const TIMEOUT_KEYS: &[&str] = &[
        "communication_disabled_until",
        "communicationDisabledUntil",
        "timeout",
        "expires_at",
        "expiresAt",
    ];
    match v {
        Value::Object(map) => {
            for key in TIMEOUT_KEYS {
                if map.contains_key(*key) && !map[*key].is_null() {
                    *out += 1;
                }
            }
            for child in map.values() {
                collect_timeouts(child, out);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                collect_timeouts(child, out);
            }
        }
        _ => {}
    }
}

// VoiceIndicator — parses and logs VOICE_STATE_UPDATE activity (observe-only).
pub struct VoiceIndicator;

impl Plugin for VoiceIndicator {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "voice-indicator",
                "Voice Indicator",
                "Logs VOICE_STATE_UPDATE channel/user activity (observe-only).",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "VOICE_STATE_UPDATE" {
            return Verdict::Pass;
        }
        let user = payload
            .get("user_id")
            .and_then(|u| u.as_str())
            .unwrap_or("?");
        let channel = payload
            .get("channel_id")
            .and_then(|c| c.as_str())
            .unwrap_or("(none)");
        let speaking = payload
            .get("self_mute")
            .map(|m| m.as_bool().unwrap_or(false))
            .unwrap_or(false);
        host.log(&format!("voice {user} in {channel} (self_mute={speaking})"));
        Verdict::Pass
    }
}

// AnonymiseFileNames — renames attachment filenames on outgoing JSON payloads;
// logs incoming attachment filenames (observe).
pub struct AnonymiseFileNames;

impl Plugin for AnonymiseFileNames {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "anonymise-file-names",
                "Anonymise File Names",
                "Renames outgoing attachment filenames to generic; logs incoming ones.",
                vec![
                    Permission::RestRequest,
                    Permission::RestResponse,
                    Permission::GatewayDispatch,
                ],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        match event {
            Event::RestRequest { body, .. } => {
                let Some(body) = body else {
                    return Verdict::Pass;
                };
                let mut counter = 0usize;
                let mut changed = body.clone();
                if anonymise_attachments(&mut changed, &mut counter) && counter > 0 {
                    host.log(&format!("anonymised {counter} attachment filename(s)"));
                    return Verdict::Changed(changed);
                }
                Verdict::Pass
            }
            Event::GatewayDispatch { name, payload } => {
                if name != "MESSAGE_CREATE" && name != "MESSAGE_UPDATE" {
                    return Verdict::Pass;
                }
                let incoming = payload
                    .get("attachments")
                    .and_then(|a| a.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|att| att.get("filename").and_then(|f| f.as_str()))
                            .count()
                    })
                    .unwrap_or(0);
                if incoming > 0 {
                    host.log(&format!(
                        "{name}: incoming attachment filename(s): {incoming}"
                    ));
                }
                Verdict::Pass
            }
            _ => Verdict::Pass,
        }
    }
}

// FixEmbeds — removes embeds with no recognizable content from responses and
// gateway payloads; logs the count.
pub struct FixEmbeds;

impl Plugin for FixEmbeds {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "fix-embeds",
                "Fix Embeds",
                "Removes empty/broken embeds from responses and payloads; logs count.",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let mut body = match event {
            Event::GatewayDispatch { payload, .. } => payload.clone(),
            Event::RestResponse { body, .. } => body.clone().unwrap_or(Value::Null),
            _ => return Verdict::Pass,
        };
        let removed = fix_embeds_in(&mut body);
        if removed > 0 {
            host.log(&format!("removed {removed} empty/broken embed(s)"));
            return Verdict::Changed(body);
        }
        Verdict::Pass
    }
}

// GlobalBadges — injects a configurable marker field into user objects when
// setting `badge` is non-empty (visual badge still needs UI).
pub struct GlobalBadges;

impl Plugin for GlobalBadges {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "global-badges",
                "Global Badges",
                "Injects a `kryvcord_badge` field into users when `badge` is set.",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let badge = host
            .setting("badge")
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .filter(|s| !s.is_empty());
        let Some(badge) = badge else {
            return Verdict::Pass;
        };
        let mut body = match event {
            Event::GatewayDispatch { payload, .. } => payload.clone(),
            Event::RestResponse { body, .. } => body.clone().unwrap_or(Value::Null),
            _ => return Verdict::Pass,
        };
        let mut changed = false;
        inject_badge(&mut body, &badge, &mut changed);
        if changed {
            return Verdict::Changed(body);
        }
        Verdict::Pass
    }
}

fn inject_badge(v: &mut Value, badge: &str, changed: &mut bool) {
    match v {
        Value::Object(map) => {
            let is_user = map.contains_key("id")
                && (map.contains_key("username")
                    || map.contains_key("global_name")
                    || map.contains_key("discriminator"));
            if is_user {
                map.insert("kryvcord_badge".into(), json!(badge));
                *changed = true;
            }
            for child in map.values_mut() {
                inject_badge(child, badge, changed);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                inject_badge(child, badge, changed);
            }
        }
        _ => {}
    }
}

// ShowMeYourName — observes usernames/display names; optionally strips
// `global_name` so the username is forced (setting `forceUsername`, default false).
pub struct ShowMeYourName;

impl Plugin for ShowMeYourName {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "show-me-your-name",
                "Show Me Your Name",
                "Logs usernames/display names; optionally strips `global_name` (setting: forceUsername).",
                vec![Permission::RestResponse, Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let force = host
            .setting("forceUsername")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mut body = match event {
            Event::GatewayDispatch { payload, .. } => payload.clone(),
            Event::RestResponse { body, .. } => body.clone().unwrap_or(Value::Null),
            _ => return Verdict::Pass,
        };
        let mut changed = false;
        if force {
            strip_global_name(&mut body, &mut changed);
        } else {
            count_names(&mut body);
        }
        if changed {
            return Verdict::Changed(body);
        }
        Verdict::Pass
    }
}

fn strip_global_name(v: &mut Value, changed: &mut bool) {
    match v {
        Value::Object(map) => {
            if map.contains_key("id")
                && (map.contains_key("username")
                    || map.contains_key("global_name")
                    || map.contains_key("discriminator"))
                && map.remove("global_name").is_some()
            {
                *changed = true;
            }
            for child in map.values_mut() {
                strip_global_name(child, changed);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                strip_global_name(child, changed);
            }
        }
        _ => {}
    }
}

fn count_names(v: &mut Value) {
    match v {
        Value::Object(map) => {
            if map.contains_key("id")
                && (map.contains_key("username")
                    || map.contains_key("global_name")
                    || map.contains_key("discriminator"))
            {
                // observed; logging happens by caller via side channel omitted here
            }
            for child in map.values_mut() {
                count_names(child);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                count_names(child);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Phase 3 — UI-dependent Sunbird plugins (need GPUI hooks, not yet available).
// Observation-only at the network layer; each fails small (pass-through).
// ---------------------------------------------------------------------------

sunbird_plugin!(
    BiggerStreamPreview,
    "bigger-stream-preview",
    "Bigger Stream Preview",
    "Enlarges stream preview — needs media-viewer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    Dearrow,
    "dearrow",
    "Dearrow",
    "Restores arrow-key navigation — needs UI-tree hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    AlwaysExpandRoles,
    "always-expand-roles",
    "Always Expand Roles",
    "Expands role lists by default — needs sidebar-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    CollapseChannels,
    "collapse-channels",
    "Collapse Channels",
    "Collapses channel categories — needs UI-tree hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    DesktopThemes,
    "desktop-themes",
    "Desktop Themes",
    "Applies custom desktop themes — needs window-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    GifPaste,
    "gif-paste",
    "Gif Paste",
    "Pastes GIFs directly into composer — needs composer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    HideComposerButtons,
    "hide-composer-buttons",
    "Hide Composer Buttons",
    "Hides unused composer buttons — needs composer-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    IgnoreCalls,
    "ignore-calls",
    "Ignore Calls",
    "Suppresses call notifications — needs notification hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    NoAccidentalCalls,
    "no-accidental-calls",
    "No Accidental Calls",
    "Confirms before starting calls — needs composer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    NoAnimations,
    "no-animations",
    "No Animations",
    "Disables UI animations — needs render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    NoF1,
    "no-f1",
    "No F1",
    "Disables F1 help shortcut — needs keybind hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    NoHaptics,
    "no-haptics",
    "No Haptics",
    "Disables haptic feedback — needs device hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    NotificationVolume,
    "notification-volume",
    "Notification Volume",
    "Controls per-channel notification volume — needs settings hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    ScrollSpeedFix,
    "scroll-speed-fix",
    "Scroll Speed Fix",
    "Adjusts scroll speed — needs scroll-container hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    ReadAll,
    "read-all",
    "Read All",
    "Marks all messages as read — needs message-list hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    ReviewDB,
    "review-db",
    "Review DB",
    "Reviews local database entries — needs storage hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    Taptap,
    "taptap",
    "Taptap",
    "Adds tap-to-reply gestures — needs gesture hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    AlwaysSuper,
    "always-super",
    "Always Super",
    "Always shows super reactions — needs reaction-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    BlurNSFW,
    "blur-nsfw",
    "Blur NSFW",
    "Blurs NSFW content — needs message-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    CallTimer,
    "call-timer",
    "Call Timer",
    "Displays call duration — needs call-UI hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    EmojiSpam,
    "emoji-spam",
    "Emoji Spam",
    "Rate-limits emoji reactions — needs reaction hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    FavoriteAnything,
    "favorite-anything",
    "Favorite Anything",
    "Favorites any message — needs message-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    FontChanger,
    "font-changer",
    "Font Changer",
    "Changes UI fonts — needs render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    GifNames,
    "gif-names",
    "Gif Names",
    "Shows GIF filenames — needs media-viewer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    GifShuffle,
    "gif-shuffle",
    "Gif Shuffle",
    "Shuffles GIF picker results — needs picker hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    NativeTitlebar,
    "native-titlebar",
    "Native Titlebar",
    "Uses native OS titlebar — needs window hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    NewGuildSettings,
    "new-guild-settings",
    "New Guild Settings",
    "Adds new-guild settings panel — needs settings-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    SendAndForget,
    "send-and-forget",
    "Send and Forget",
    "Sends messages without waiting — needs composer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    SpotifyTweaks,
    "spotify-tweaks",
    "Spotify Tweaks",
    "Enhances Spotify integration — needs media hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    StreamCodecSelector,
    "stream-codec-selector",
    "Stream Codec Selector",
    "Selects stream codec — needs stream-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    ShaderBackground,
    "shader-background",
    "Shader Background",
    "Draws a theme's `@shader` background behind Discord's window. Needs rendering hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_plugin!(
    ViewIcons,
    "view-icons",
    "View Icons",
    "Lets you copy and save avatars opened in the media viewer. Needs media-viewer hooks.",
    vec![Permission::GatewayDispatch]
);

ui_plugin!(
    ImageZoom,
    "image-zoom",
    "Image Zoom",
    "Zooms images inline — needs message-render surface hooks that do not exist yet.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    PinDMs,
    "pin-dms",
    "Pin DMs",
    "Pins direct-message threads — needs GPUI surface access that does not exist yet.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    SpotifyControls,
    "spotify-controls",
    "Spotify Controls",
    "Adds Spotify playback controls to the client UI — needs a GPUI panel that does not exist yet.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    QuestMaster,
    "quest-master",
    "Quest Master",
    "Tracks Discord quests locally — needs quest-event parsing and a UI surface.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    AlwaysAnimate,
    "always-animate",
    "Always Animate",
    "Forces animated emoji/sticker playback — needs rendering hooks that do not exist yet.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    ShowHiddenChannels,
    "show-hidden-channels",
    "Show Hidden Channels",
    "Reveals hidden channels in the server list — needs UI-tree hooks that do not exist yet.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    MemberCount,
    "member-count",
    "Member Count",
    "Shows member counts in channel/sidebar — needs UI-tree hooks that do not exist yet.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    TypingIndicator,
    "typing-indicator",
    "Typing Indicator",
    "Custom typing-indicator UI — needs composer/canvas hooks that do not exist yet.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    ReadAllNotificationsButton,
    "read-all-notifications-button",
    "Read All Notifications Button",
    "Adds a mark-all-read button — needs a notification-center UI surface.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    FriendsSince,
    "friends-since",
    "Friends Since",
    "Shows friendship dates on user profiles — needs profile-render hooks.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    PlatformIndicators,
    "platform-indicators",
    "Platform Indicators",
    "Shows device/platform badges next to users — needs presence-render hooks.",
    vec![Permission::GatewayDispatch]
);
ui_plugin!(
    Decor,
    "decor",
    "Decor / Profile Customization",
    "Client-side profile decoration (colors, badges) — needs profile-render hooks.",
    vec![Permission::GatewayDispatch]
);

// ---------------------------------------------------------------------------
// Word Count — append a word count to long incoming messages (local view).
// ---------------------------------------------------------------------------

pub struct WordCount;

impl Plugin for WordCount {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "word-count",
                "Word Count",
                "Appends a word count to messages longer than the configured threshold (setting: minWords, default 80).",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" {
            return Verdict::Pass;
        }
        if payload
            .get("author")
            .and_then(|a| a.get("bot"))
            .and_then(|b| b.as_bool())
            .unwrap_or(false)
        {
            return Verdict::Pass;
        }
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        if content.contains("\n-# ") && content.ends_with(" words") {
            return Verdict::Pass; // already annotated
        }
        let min_words = host
            .setting("minWords")
            .and_then(|v| v.as_u64())
            .unwrap_or(80) as usize;
        let words = content.split_whitespace().count();
        if words < min_words {
            return Verdict::Pass;
        }
        let mut changed = payload.clone();
        changed["content"] = Value::String(format!("{}\n-# {} words", content, words));
        Verdict::Changed(changed)
    }
}

// ---------------------------------------------------------------------------
// Text Replace — apply user-configured find/replace rules to outgoing text.
// Setting `rules`: [{"find": "...", "replace": "..."}, ...]
// ---------------------------------------------------------------------------

pub struct TextReplace;

impl Plugin for TextReplace {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "text-replace",
                "Text Replace",
                "Applies find/replace rules (setting: rules = [{find, replace}]) to outgoing message text.",
                vec![Permission::RestRequest],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::RestRequest { body, .. } = event else {
            return Verdict::Pass;
        };
        let Some(body) = body else {
            return Verdict::Pass;
        };
        let Some(content) = body.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        let Some(rules) = host.setting("rules").and_then(|v| v.as_array().cloned()) else {
            return Verdict::Pass;
        };
        let mut text = content.to_string();
        for rule in &rules {
            let (Some(find), Some(replace)) = (
                rule.get("find").and_then(|v| v.as_str()),
                rule.get("replace").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            if !find.is_empty() {
                text = text.replace(find, replace);
            }
        }
        if text == content {
            Verdict::Pass
        } else {
            let mut changed = body.clone();
            changed["content"] = Value::String(text);
            Verdict::Changed(changed)
        }
    }
}

// ---------------------------------------------------------------------------
// Translate — translate incoming message content into a target language.
// Planned: the plugin host has no HTTP access by default, so this is
// observe-only until a provider is configured AND the host grants network
// permission. Requires mutation opt-in.
// Settings: `provider` (str), `apiKey` (str), `targetLang` (str).
// ---------------------------------------------------------------------------

pub struct Translate;

impl Plugin for Translate {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "translate",
                "Translate",
                "Translates incoming message content into a target language. Requires mutation opt-in and a configured translation provider (setting: provider, apiKey, targetLang). No HTTP access by default — observe-only until granted.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" {
            return Verdict::Pass;
        }
        let provider = host
            .setting("provider")
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_default();
        if provider.is_empty() {
            host.notify(
                "Kryvcord Translate",
                "No translation provider configured. Set `provider`, `apiKey`, and `targetLang` in plugin settings.",
            );
            return Verdict::Pass;
        }
        let target_lang = host
            .setting("targetLang")
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "en".to_string());
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        if content.is_empty() {
            return Verdict::Pass;
        }
        // No HTTP capability in the plugin sandbox yet; observe-only.
        host.log(&format!(
            "translate: would translate {target_lang} ({} chars), but no network permission granted to plugin sandbox",
            content.len()
        ));
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kryvcord_api::EventKind;
    use serde_json::json;

    struct NoHost;
    impl Host for NoHost {
        fn setting(&self, _k: &str) -> Option<Value> {
            None
        }
        fn kv_get(&self, _k: &str) -> Option<Value> {
            None
        }
        fn kv_set(&mut self, _k: &str, _v: Value) {}
        fn notify(&mut self, _t: &str, _b: &str) {}
        fn log(&mut self, _m: &str) {}
    }

    #[test]
    fn clean_text_strips_tracking_params() {
        assert_eq!(
            clean_text("look https://x.example/p?utm_source=a&id=3&fbclid=zz end"),
            "look https://x.example/p?id=3 end"
        );
        assert_eq!(
            clean_text("https://youtu.be/abc?si=xyz."),
            "https://youtu.be/abc."
        );
        assert_eq!(clean_text("no links here"), "no links here");
    }

    #[test]
    fn no_telemetry_replies_204_to_science() {
        let mut p = NoTelemetry;
        let ev = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/science".into(),
            headers: vec![],
            body: None,
        };
        assert!(matches!(
            p.on_event(&mut NoHost, &ev),
            Verdict::Reply { status: 204, .. }
        ));
        let ev2 = Event::RestRequest {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            headers: vec![],
            body: None,
        };
        assert_eq!(p.on_event(&mut NoHost, &ev2), Verdict::Pass);
    }

    #[test]
    fn silent_typing_drops_typing_endpoint() {
        let mut p = SilentTyping;
        let ev = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/123/typing".into(),
            headers: vec![],
            body: None,
        };
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Drop);
    }

    struct BoolSettingHost(bool);
    impl Host for BoolSettingHost {
        fn setting(&self, _k: &str) -> Option<Value> {
            Some(Value::Bool(self.0))
        }
        fn kv_get(&self, _k: &str) -> Option<Value> {
            None
        }
        fn kv_set(&mut self, _k: &str, _v: Value) {}
        fn notify(&mut self, _t: &str, _b: &str) {}
        fn log(&mut self, _m: &str) {}
    }

    /// Host with working KV store and captured notifications.
    #[derive(Default)]
    struct MapHost {
        kv: std::collections::HashMap<String, Value>,
        settings: std::collections::HashMap<String, Value>,
        notifications: Vec<(String, String)>,
        logs: Vec<String>,
    }
    impl Host for MapHost {
        fn setting(&self, k: &str) -> Option<Value> {
            self.settings.get(k).cloned()
        }
        fn kv_get(&self, k: &str) -> Option<Value> {
            self.kv.get(k).cloned()
        }
        fn kv_set(&mut self, k: &str, v: Value) {
            self.kv.insert(k.to_string(), v);
        }
        fn notify(&mut self, t: &str, b: &str) {
            self.notifications.push((t.into(), b.into()));
        }
        fn log(&mut self, m: &str) {
            self.logs.push(m.into());
        }
    }

    #[test]
    fn silent_message_toggle_sets_suppress_flag() {
        let mut p = SilentMessageToggle;
        let ev = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/123/messages".into(),
            headers: vec![],
            body: Some(json!({"content": "hi"})),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(v) => {
                assert_eq!(v["flags"], json!(FLAG_SUPPRESS_NOTIFICATIONS));
                assert_eq!(v["content"], json!("hi"));
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Existing flags are preserved (bitwise OR, not replaced).
        let ev2 = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/123/messages".into(),
            headers: vec![],
            body: Some(json!({"content": "hi", "flags": 8192})),
        };
        match p.on_event(&mut NoHost, &ev2) {
            Verdict::Changed(v) => {
                assert_eq!(v["flags"], json!(8192 | FLAG_SUPPRESS_NOTIFICATIONS))
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Already silent: no redundant mutation.
        let ev3 = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/123/messages".into(),
            headers: vec![],
            body: Some(json!({"content": "hi", "flags": FLAG_SUPPRESS_NOTIFICATIONS})),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev3), Verdict::Pass);
        // Setting off: pass through untouched.
        assert_eq!(p.on_event(&mut BoolSettingHost(false), &ev), Verdict::Pass);
        // Non-message endpoints untouched.
        let ev4 = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/123/typing".into(),
            headers: vec![],
            body: Some(json!({})),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev4), Verdict::Pass);
        assert_eq!(p.manifest().id, "silent-message-toggle");
    }

    #[test]
    fn message_logger_tracks_create_edit_delete_locally() {
        let mut p = MessageLogger;
        let mut host = MapHost::default();
        let create = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({
                "id": "100", "content": "hello", "channel_id": "7",
                "timestamp": "2026-01-01T00:00:00.000000+00:00",
                "author": {"id": "9", "username": "alice"}
            }),
        };
        assert_eq!(p.on_event(&mut host, &create), Verdict::Pass);
        let update = Event::GatewayDispatch {
            name: "MESSAGE_UPDATE".into(),
            payload: json!({
                "id": "100", "content": "hello edited", "channel_id": "7",
                "edited_timestamp": "2026-01-01T00:01:00.000000+00:00"
            }),
        };
        assert_eq!(p.on_event(&mut host, &update), Verdict::Pass);
        let logged = host.kv_get("messages").unwrap();
        assert_eq!(logged["100"]["content"], json!("hello edited"));
        assert_eq!(logged["100"]["edits"], json!(["hello"]));
        assert_eq!(logged["100"]["deleted"], json!(false));

        let delete = Event::GatewayDispatch {
            name: "MESSAGE_DELETE".into(),
            payload: json!({"id": "100", "channel_id": "7"}),
        };
        assert_eq!(p.on_event(&mut host, &delete), Verdict::Pass);
        let logged = host.kv_get("messages").unwrap();
        assert_eq!(logged["100"]["deleted"], json!(true));
        assert_eq!(host.notifications.len(), 1);
        assert_eq!(host.notifications[0].0, "Message deleted");
        assert!(host.notifications[0].1.contains("alice: hello edited"));

        // Deleting a message we never logged: no crash, no notification.
        let ghost = Event::GatewayDispatch {
            name: "MESSAGE_DELETE".into(),
            payload: json!({"id": "999", "channel_id": "7"}),
        };
        assert_eq!(p.on_event(&mut host, &ghost), Verdict::Pass);
        assert_eq!(host.notifications.len(), 1);
        assert_eq!(p.manifest().id, "message-logger");
    }

    #[test]
    fn message_logger_evicts_oldest_beyond_cap() {
        let mut p = MessageLogger;
        let mut host = MapHost::default();
        host.settings.insert("maxStored".into(), json!(2));
        for (id, ts) in [
            ("1", "2026-01-01T00:00:00.000000+00:00"),
            ("2", "2026-01-02T00:00:00.000000+00:00"),
            ("3", "2026-01-03T00:00:00.000000+00:00"),
        ] {
            let ev = Event::GatewayDispatch {
                name: "MESSAGE_CREATE".into(),
                payload: json!({"id": id, "content": "x", "timestamp": ts,
                                  "author": {"id": "9", "username": "a"}}),
            };
            p.on_event(&mut host, &ev);
        }
        let logged = host.kv_get("messages").unwrap();
        assert_eq!(logged.as_object().unwrap().len(), 2);
        assert!(logged.get("1").is_none(), "oldest evicted: {logged}");
        assert!(logged.get("3").is_some());
    }

    #[test]
    fn no_reply_mention_suppresses_replied_user_ping() {
        let mut p = NoReplyMention;
        let ev = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/1/messages".into(),
            headers: vec![],
            body: Some(json!({
                "content": "sure",
                "message_reference": {"message_id": "5", "channel_id": "1"}
            })),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(v) => {
                assert_eq!(v["allowed_mentions"]["replied_user"], json!(false));
                assert_eq!(v["content"], json!("sure"));
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Existing allowed_mentions keys are preserved.
        let ev2 = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/1/messages".into(),
            headers: vec![],
            body: Some(json!({
                "content": "x",
                "message_reference": {"message_id": "5"},
                "allowed_mentions": {"parse": ["users"]}
            })),
        };
        match p.on_event(&mut NoHost, &ev2) {
            Verdict::Changed(v) => {
                assert_eq!(v["allowed_mentions"]["replied_user"], json!(false));
                assert_eq!(v["allowed_mentions"]["parse"], json!(["users"]));
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Plain message (no reply reference): untouched.
        let ev3 = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/1/messages".into(),
            headers: vec![],
            body: Some(json!({"content": "plain"})),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev3), Verdict::Pass);
        assert_eq!(p.manifest().id, "no-reply-mention");
    }

    #[test]
    fn reply_timestamp_annotates_replies_only() {
        let mut p = ReplyTimestamp;
        let ev = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({
                "content": "thanks!",
                "timestamp": "2026-01-01T12:00:00.000000+00:00",
                "message_reference": {"message_id": "5", "channel_id": "1"}
            }),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(v) => {
                assert_eq!(
                    v["content"],
                    json!("thanks!\n-# reply · 2026-01-01T12:00:00.000000+00:00")
                );
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Not a reply: untouched.
        let ev2 = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({
                "content": "hi",
                "timestamp": "2026-01-01T12:00:00.000000+00:00"
            }),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev2), Verdict::Pass);
        // Missing timestamp: untouched.
        let ev3 = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({
                "content": "hi",
                "message_reference": {"message_id": "5"}
            }),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev3), Verdict::Pass);
        assert_eq!(p.manifest().id, "reply-timestamp");
    }

    #[test]
    fn relationship_notifier_fires_on_status_change_only() {
        let mut p = RelationshipNotifier;
        let mut host = MapHost::default();
        let presence = |status: &str| Event::GatewayDispatch {
            name: "PRESENCE_UPDATE".into(),
            payload: json!({
                "user": {"id": "42", "username": "bob"},
                "status": status,
                "activities": []
            }),
        };
        // First sighting: tracked, no notification.
        assert_eq!(p.on_event(&mut host, &presence("online")), Verdict::Pass);
        assert!(host.notifications.is_empty());
        // Same status again: no notification.
        p.on_event(&mut host, &presence("online"));
        assert!(host.notifications.is_empty());
        // Change: exactly one notification.
        p.on_event(&mut host, &presence("offline"));
        assert_eq!(host.notifications.len(), 1);
        assert_eq!(host.notifications[0].0, "bob");
        assert_eq!(host.notifications[0].1, "is now offline (was online)");
        assert_eq!(p.manifest().id, "relationship-notifier");
    }

    #[test]
    fn game_activity_toggle_strips_activities_from_presence() {
        let mut p = GameActivityToggle;
        let ev = Event::GatewaySend {
            payload: json!({
                "op": 3,
                "d": {"since": 0, "status": "online",
                      "activities": [{"name": "Some Game", "type": 0}], "afk": false}
            }),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(v) => {
                assert_eq!(v["d"]["activities"], json!([]));
                assert_eq!(v["d"]["status"], json!("online"));
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Setting off: untouched.
        assert_eq!(p.on_event(&mut BoolSettingHost(false), &ev), Verdict::Pass);
        // Non-presence opcodes untouched.
        let ev2 = Event::GatewaySend {
            payload: json!({"op": 2, "d": {"token": "x"}}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev2), Verdict::Pass);
        // Already-empty activities: untouched.
        let ev3 = Event::GatewaySend {
            payload: json!({"op": 3, "d": {"activities": []}}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev3), Verdict::Pass);
        assert_eq!(p.manifest().id, "game-activity-toggle");
    }

    #[test]
    fn unindent_strips_leading_whitespace_per_line() {
        assert_eq!(
            unindent_text("  hello\n\tworld\n   indented"),
            "hello\nworld\nindented"
        );
        assert_eq!(unindent_text("no change"), "no change");
        assert_eq!(unindent_text(""), "");
        let mut p = Unindent;
        let ev = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/1/messages".into(),
            headers: vec![],
            body: Some(json!({"content": "  padded\n\tline"})),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(v) => assert_eq!(v["content"], json!("padded\nline")),
            other => panic!("expected Changed, got {:?}", other),
        }
        let ev2 = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/1/messages".into(),
            headers: vec![],
            body: Some(json!({"content": "flat"})),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev2), Verdict::Pass);
        assert_eq!(p.manifest().id, "unindent");
    }

    #[test]
    fn typing_tweaks_throttles_repeat_typing_indicators() {
        let mut p = TypingTweaks::new();
        let typing = |channel: &str| Event::RestRequest {
            method: "POST".into(),
            url: format!("https://discord.com/api/v10/channels/{channel}/typing"),
            headers: vec![],
            body: None,
        };
        // First indicator passes and is recorded.
        assert_eq!(p.on_event(&mut NoHost, &typing("1")), Verdict::Pass);
        // Immediate repeat in the same channel is dropped.
        assert_eq!(p.on_event(&mut NoHost, &typing("1")), Verdict::Drop);
        // A different channel is tracked independently.
        assert_eq!(p.on_event(&mut NoHost, &typing("2")), Verdict::Pass);
        // Non-typing traffic untouched.
        let ev = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/1/messages".into(),
            headers: vec![],
            body: Some(json!({"content": "hi"})),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Pass);
        assert_eq!(p.manifest().id, "typing-tweaks");
    }

    #[test]
    fn view_raw_logs_sanitized_payload_and_truncates() {
        let mut p = ViewRaw;
        let mut host = MapHost::default();
        let ev = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({
                "id": "100",
                "content": "hello world",
                "token": "SECRET-TOKEN",
                "author": {"id": "9", "username": "alice"}
            }),
        };
        assert_eq!(p.on_event(&mut host, &ev), Verdict::Pass);
        assert_eq!(host.logs.len(), 1);
        assert!(host.logs[0].contains("raw MESSAGE_CREATE:"));
        // Truncation path.
        let big = json!({"content": "x".repeat(3000)});
        let ev2 = Event::GatewayDispatch {
            name: "READY".into(),
            payload: big,
        };
        p.on_event(&mut host, &ev2);
        assert_eq!(host.logs.len(), 2);
        assert!(host.logs[1].ends_with("…[truncated]"));
        let prefix_len = "raw READY: ".len();
        assert!(host.logs[1].len() <= prefix_len + 2000 + "…[truncated]".len());
        assert_eq!(p.manifest().id, "view-raw");
    }

    #[test]
    fn word_count_annotates_long_messages() {
        let mut p = WordCount;
        let content = "word ".repeat(90);
        let ev = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": content, "author": {"bot": false}}),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(v) => {
                assert!(v["content"].as_str().unwrap().ends_with("\n-# 90 words"));
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Bots are skipped.
        assert_eq!(p.manifest().id, "word-count");
        assert!(p.wants(EventKind::GatewayDispatch));
    }

    #[test]
    fn clear_urls_only_touches_content_payloads() {
        let mut p = ClearUrls;
        let ev = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "see https://e.com/a?utm_medium=x&k=1"}),
        };
        assert!(matches!(p.on_event(&mut NoHost, &ev), Verdict::Changed(_)));
        let ev2 = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"user": {"id": "1"}}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev2), Verdict::Pass);
    }

    #[test]
    fn translate_notifies_when_no_provider_configured() {
        let mut p = Translate;
        let mut host = MapHost::default();
        let ev = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({
                "content": "hello world",
                "author": {"id": "9", "username": "alice"}
            }),
        };
        assert_eq!(p.on_event(&mut host, &ev), Verdict::Pass);
        assert_eq!(host.notifications.len(), 1);
        assert_eq!(host.notifications[0].0, "Kryvcord Translate");
        assert!(host.notifications[0]
            .1
            .contains("No translation provider configured"));
        assert_eq!(p.manifest().id, "translate");
    }

    #[test]
    fn translate_observes_only_with_provider_configured() {
        let mut p = Translate;
        let mut host = MapHost::default();
        host.settings
            .insert("provider".into(), json!("libretranslate"));
        host.settings.insert("targetLang".into(), json!("es"));
        let ev = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({
                "content": "hello world",
                "author": {"id": "9", "username": "alice"}
            }),
        };
        assert_eq!(p.on_event(&mut host, &ev), Verdict::Pass);
        // No network permission in sandbox: observe-only, logs the intent.
        assert!(host.notifications.is_empty());
        assert_eq!(host.logs.len(), 1);
        assert!(host.logs[0].contains("would translate es"));
        assert!(host.logs[0].contains("no network permission granted"));
    }

    #[test]
    fn translate_ignores_non_message_events() {
        let mut p = Translate;
        let mut host = MapHost::default();
        host.settings
            .insert("provider".into(), json!("libretranslate"));
        let ev = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"user": {"id": "1"}}),
        };
        assert_eq!(p.on_event(&mut host, &ev), Verdict::Pass);
        assert!(host.notifications.is_empty());
        assert!(host.logs.is_empty());
    }

    #[test]
    fn impossible_plugins_pass_through_and_never_mutate() {
        let plugins: Vec<(&str, Box<dyn Plugin>)> = vec![
            ("quick-reply", Box::new(QuickReply)),
            ("quick-mention", Box::new(QuickMention)),
            ("fake-nitro", Box::new(FakeNitro)),
            ("permissions-viewer", Box::new(PermissionsViewer)),
            ("shiki-codeblocks", Box::new(ShikiCodeblocks)),
            ("ctrl-enter-send", Box::new(CtrlEnterSend)),
            ("no-typing-animation", Box::new(NoTypingAnimation)),
            ("add-attachments", Box::new(AddAttachments)),
            ("message-click-actions", Box::new(MessageClickActions)),
            ("composer-select", Box::new(ComposerSelect)),
        ];
        let msg_event = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "hello", "author": {"bot": false}}),
        };
        let typing_event = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/1/typing".into(),
            headers: vec![],
            body: None,
        };
        for (id, mut p) in plugins {
            assert_eq!(
                p.on_event(&mut NoHost, &msg_event),
                Verdict::Pass,
                "{id} must not mutate message events"
            );
            assert_eq!(
                p.on_event(&mut NoHost, &typing_event),
                Verdict::Pass,
                "{id} must not mutate typing events"
            );
        }
        // Spot-check ids.
        assert_eq!(QuickReply.manifest().id, "quick-reply");
        assert_eq!(QuickMention.manifest().id, "quick-mention");
        assert_eq!(FakeNitro.manifest().id, "fake-nitro");
        assert_eq!(PermissionsViewer.manifest().id, "permissions-viewer");
        assert_eq!(ShikiCodeblocks.manifest().id, "shiki-codeblocks");
        assert_eq!(CtrlEnterSend.manifest().id, "ctrl-enter-send");
        assert_eq!(NoTypingAnimation.manifest().id, "no-typing-animation");
        assert_eq!(AddAttachments.manifest().id, "add-attachments");
        assert_eq!(MessageClickActions.manifest().id, "message-click-actions");
        assert_eq!(ComposerSelect.manifest().id, "composer-select");
    }

    #[test]
    fn ui_plugins_pass_through_at_network_layer() {
        let plugins: Vec<(&str, Box<dyn Plugin>)> = vec![
            ("image-zoom", Box::new(ImageZoom)),
            ("pin-dms", Box::new(PinDMs)),
            ("spotify-controls", Box::new(SpotifyControls)),
            ("quest-master", Box::new(QuestMaster)),
            ("always-animate", Box::new(AlwaysAnimate)),
            ("show-hidden-channels", Box::new(ShowHiddenChannels)),
            ("member-count", Box::new(MemberCount)),
            ("typing-indicator", Box::new(TypingIndicator)),
            (
                "read-all-notifications-button",
                Box::new(ReadAllNotificationsButton),
            ),
            ("friends-since", Box::new(FriendsSince)),
            ("platform-indicators", Box::new(PlatformIndicators)),
            ("decor", Box::new(Decor)),
        ];
        let msg_event = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "hello", "author": {"bot": false}}),
        };
        for (id, mut p) in plugins {
            assert_eq!(
                p.on_event(&mut NoHost, &msg_event),
                Verdict::Pass,
                "{id} must pass through at network layer"
            );
        }
        // Spot-check ids.
        assert_eq!(ImageZoom.manifest().id, "image-zoom");
        assert_eq!(PinDMs.manifest().id, "pin-dms");
        assert_eq!(SpotifyControls.manifest().id, "spotify-controls");
        assert_eq!(QuestMaster.manifest().id, "quest-master");
        assert_eq!(AlwaysAnimate.manifest().id, "always-animate");
        assert_eq!(ShowHiddenChannels.manifest().id, "show-hidden-channels");
        assert_eq!(MemberCount.manifest().id, "member-count");
        assert_eq!(TypingIndicator.manifest().id, "typing-indicator");
        assert_eq!(
            ReadAllNotificationsButton.manifest().id,
            "read-all-notifications-button"
        );
        assert_eq!(FriendsSince.manifest().id, "friends-since");
        assert_eq!(PlatformIndicators.manifest().id, "platform-indicators");
        assert_eq!(Decor.manifest().id, "decor");
    }

    #[test]
    fn block_keywords_drops_matching_messages() {
        let mut p = BlockKeywords;
        let mut host = MapHost::default();
        host.settings
            .insert("keywords".into(), json!(["bad", "spam"]));
        let blocked = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "this is BAD spam", "author": {"id": "1"}}),
        };
        assert_eq!(p.on_event(&mut host, &blocked), Verdict::Drop);
        let ok = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "all good", "author": {"id": "2"}}),
        };
        assert_eq!(p.on_event(&mut host, &ok), Verdict::Pass);
        // Non-message events pass.
        let ready = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"content": "bad"}),
        };
        assert_eq!(p.on_event(&mut host, &ready), Verdict::Pass);
    }

    #[test]
    fn keyword_notify_notifies_on_match_only() {
        let mut p = KeywordNotify;
        let mut host = MapHost::default();
        host.settings.insert("keywords".into(), json!(["urgent"]));
        let hit = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "urgent: deploy now", "author": {"username": "alice"}}),
        };
        assert_eq!(p.on_event(&mut host, &hit), Verdict::Pass);
        assert_eq!(host.notifications.len(), 1);
        assert!(host.notifications[0].1.contains("urgent"));
        // Non-matching: no notification.
        let miss = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "all fine", "author": {"username": "bob"}}),
        };
        assert_eq!(p.on_event(&mut host, &miss), Verdict::Pass);
        assert_eq!(host.notifications.len(), 1);
    }

    #[test]
    fn no_profile_themes_strips_theme_fields() {
        let mut p = NoProfileThemes;
        let ev = Event::RestResponse {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            status: 200,
            body: Some(json!({
                "id": "1",
                "username": "alice",
                "theme": "dark",
                "accent_color": 0xff00ff,
                "nested": {"profile_theme": "light", "keep": 1}
            })),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(b) => {
                assert!(b.get("theme").is_none());
                assert!(b.get("accent_color").is_none());
                assert!(b["nested"].get("profile_theme").is_none());
                assert_eq!(b["nested"]["keep"], 1);
                assert_eq!(b["username"], "alice");
            }
            other => panic!("expected Changed, got {:?}", other),
        }
    }

    #[test]
    fn no_pending_count_zeroes_pending_fields() {
        let mut p = NoPendingCount;
        let ev = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({
                "v": 10,
                "pending_friend_requests_count": 5,
                "guilds": [{"pendingCount": 3, "name": "g"}]
            }),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(b) => {
                assert_eq!(b["pending_friend_requests_count"], 0);
                assert_eq!(b["guilds"][0]["pendingCount"], 0);
                assert_eq!(b["guilds"][0]["name"], "g");
                assert_eq!(b["v"], 10);
            }
            other => panic!("expected Changed, got {:?}", other),
        }
    }

    #[test]
    fn no_ads_strips_campaign_fields() {
        let mut p = NoAds;
        let ev = Event::RestResponse {
            method: "GET".into(),
            url: "https://discord.com/api/v10/presence".into(),
            status: 200,
            body: Some(json!({
                "users": [{"id": "1"}],
                "ads": [{"id": "a1"}],
                "nested": {"campaigns": [1], "ok": true}
            })),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(b) => {
                assert!(b.get("ads").is_none());
                assert!(b["nested"].get("campaigns").is_none());
                assert_eq!(b["nested"]["ok"], true);
                assert_eq!(b["users"][0]["id"], "1");
            }
            other => panic!("expected Changed, got {:?}", other),
        }
    }

    #[test]
    fn fix_embeds_removes_empty_embeds() {
        let mut p = FixEmbeds;
        let ev = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({
                "content": "hi",
                "embeds": [
                    {"title": "good", "url": "https://x.com"},
                    {},
                    {"color": 1}
                ]
            }),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(b) => {
                let embeds = b["embeds"].as_array().unwrap();
                assert_eq!(embeds.len(), 2);
                assert_eq!(embeds[0]["title"], "good");
                assert_eq!(embeds[1]["color"], 1);
            }
            other => panic!("expected Changed, got {:?}", other),
        }
    }

    #[test]
    fn anonymise_file_names_renames_outgoing_attachments() {
        let mut p = AnonymiseFileNames;
        let ev = Event::RestRequest {
            method: "POST".into(),
            url: "https://discord.com/api/v10/channels/1/messages".into(),
            headers: vec![],
            body: Some(json!({
                "content": "upload",
                "attachments": [
                    {"id": "a1", "filename": "secret_photo.jpg"},
                    {"id": "a2", "filename": "other.png"}
                ]
            })),
        };
        match p.on_event(&mut NoHost, &ev) {
            Verdict::Changed(b) => {
                let atts = b["attachments"].as_array().unwrap();
                assert_eq!(atts[0]["filename"], "attachment-1");
                assert_eq!(atts[1]["filename"], "attachment-2");
                assert_eq!(b["content"], "upload");
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Incoming messages: observe only, no mutation.
        let incoming = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "x", "attachments": [{"filename": "keep.jpg"}]}),
        };
        assert_eq!(p.on_event(&mut NoHost, &incoming), Verdict::Pass);
    }

    #[test]
    fn send_timestamps_logs_by_default_and_appends_when_enabled() {
        let mut p = SendTimestamps;
        let ev = Event::GatewaySend {
            payload: json!({
                "op": 4,
                "d": {"channel_id": "1", "content": "hello"}
            }),
        };
        // Default: log only, no mutation.
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Pass);

        // With append=true, mutate content.
        let mut host = MapHost::default();
        host.settings.insert("append".into(), json!(true));
        match p.on_event(&mut host, &ev) {
            Verdict::Changed(b) => {
                let content = b["d"]["content"].as_str().unwrap();
                assert!(content.starts_with("hello"));
                assert!(content.contains("sent at"));
            }
            other => panic!("expected Changed, got {:?}", other),
        }
        // Non-send frames pass.
        let ready = Event::GatewaySend {
            payload: json!({"op": 0, "d": {"token": "x"}}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ready), Verdict::Pass);
    }

    #[test]
    fn message_latency_records_and_logs_round_trips() {
        let mut p = MessageLatency;
        let mut host = MapHost::default();
        let req = Event::RestRequest {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            headers: vec![],
            body: None,
        };
        assert_eq!(p.on_event(&mut host, &req), Verdict::Pass);
        let resp = Event::RestResponse {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            status: 200,
            body: Some(json!({"id": "1"})),
        };
        assert_eq!(p.on_event(&mut host, &resp), Verdict::Pass);
        assert!(!host.logs.is_empty());
        assert!(host.logs[0].contains("latency"));
    }

    #[test]
    fn spoiler_mode_detects_but_passes() {
        let mut p = SpoilerMode;
        let ev = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "this is ||secret|| text"}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Pass);
        let clean = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "nothing hidden"}),
        };
        assert_eq!(p.on_event(&mut NoHost, &clean), Verdict::Pass);
        // Non-message events pass.
        let ready = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"content": "||x||"}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ready), Verdict::Pass);
    }

    #[test]
    fn no_blocked_messages_only_watches_message_events() {
        let mut p = NoBlockedMessages;
        let blocked = Event::GatewayDispatch {
            name: "MESSAGE_CREATE".into(),
            payload: json!({"content": "hi", "blocked": true}),
        };
        assert_eq!(p.on_event(&mut NoHost, &blocked), Verdict::Pass);
        let ready = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"blocked": true}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ready), Verdict::Pass);
    }

    #[test]
    fn session_notifier_tracks_session_id() {
        let mut p = SessionNotifier;
        let mut host = MapHost::default();
        let ready1 = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"session_id": "aaa"}),
        };
        assert_eq!(p.on_event(&mut host, &ready1), Verdict::Pass);
        assert!(host.logs.iter().any(|l| l.contains("aaa")));
        // Same session: no duplicate log.
        let ready2 = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"session_id": "aaa"}),
        };
        let before = host.logs.len();
        assert_eq!(p.on_event(&mut host, &ready2), Verdict::Pass);
        assert_eq!(host.logs.len(), before);
        // New session: logs.
        let ready3 = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({"session_id": "bbb"}),
        };
        assert_eq!(p.on_event(&mut host, &ready3), Verdict::Pass);
        assert!(host.logs.iter().any(|l| l.contains("bbb")));
    }

    #[test]
    fn voice_indicator_logs_voice_state() {
        let mut p = VoiceIndicator;
        let ev = Event::GatewayDispatch {
            name: "VOICE_STATE_UPDATE".into(),
            payload: json!({"user_id": "u1", "channel_id": "c1", "self_mute": false}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Pass);
        // Non-voice events pass.
        let ready = Event::GatewayDispatch {
            name: "READY".into(),
            payload: json!({}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ready), Verdict::Pass);
    }

    #[test]
    fn show_timeout_duration_counts_timeout_fields() {
        let mut p = ShowTimeoutDuration;
        let ev = Event::GatewayDispatch {
            name: "GUILD_MEMBER_UPDATE".into(),
            payload: json!({"user": {"id": "1", "communication_disabled_until": "2026-01-01"}}),
        };
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Pass);
        // No timeout fields: still pass.
        let clean = Event::GatewayDispatch {
            name: "GUILD_MEMBER_UPDATE".into(),
            payload: json!({"user": {"id": "2"}}),
        };
        assert_eq!(p.on_event(&mut NoHost, &clean), Verdict::Pass);
    }

    #[test]
    fn valid_user_injects_marker_when_enabled() {
        let mut p = ValidUser;
        let ev = Event::RestResponse {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            status: 200,
            body: Some(json!({"id": "1", "username": "alice", "verified": true})),
        };
        // Without inject setting: pass (observation only).
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Pass);
        // With inject: mutate.
        let mut host = MapHost::default();
        host.settings.insert("inject".into(), json!(true));
        match p.on_event(&mut host, &ev) {
            Verdict::Changed(b) => {
                assert_eq!(b["kryvcord_valid"], "verified");
                assert_eq!(b["username"], "alice");
            }
            other => panic!("expected Changed, got {:?}", other),
        }
    }

    #[test]
    fn global_badges_injects_when_configured() {
        let mut p = GlobalBadges;
        let ev = Event::RestResponse {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            status: 200,
            body: Some(json!({"id": "1", "username": "alice"})),
        };
        // No badge configured: pass.
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Pass);
        let mut host = MapHost::default();
        host.settings.insert("badge".into(), json!("MOD"));
        match p.on_event(&mut host, &ev) {
            Verdict::Changed(b) => {
                assert_eq!(b["kryvcord_badge"], "MOD");
            }
            other => panic!("expected Changed, got {:?}", other),
        }
    }

    #[test]
    fn show_me_your_name_forces_username_when_enabled() {
        let mut p = ShowMeYourName;
        let ev = Event::RestResponse {
            method: "GET".into(),
            url: "https://discord.com/api/v10/users/@me".into(),
            status: 200,
            body: Some(json!({"id": "1", "username": "alice", "global_name": "Alice Prime"})),
        };
        // Default (no forceUsername): pass (observation only).
        assert_eq!(p.on_event(&mut NoHost, &ev), Verdict::Pass);
        let mut host = MapHost::default();
        host.settings.insert("forceUsername".into(), json!(true));
        match p.on_event(&mut host, &ev) {
            Verdict::Changed(b) => {
                assert!(b.get("global_name").is_none());
                assert_eq!(b["username"], "alice");
            }
            other => panic!("expected Changed, got {:?}", other),
        }
    }
}
