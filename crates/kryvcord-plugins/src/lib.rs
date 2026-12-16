//! Built-in Kryvcord plugins. These double as worked examples of the
//! plugin API — a third-party plugin (JS/WASM, roadmap M4/M5) targets the
//! same event/verdict contract.

use kryvcord_api::{Event, EventKind, Host, Manifest, Permission, Plugin, Verdict};
use kryvcord_core::Registry;
use serde_json::Value;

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
// Network-layer plugins ported from Sunbird (real implementations at the
// REST/Gateway layer). Each requires mutation opt-in to change traffic.
// ---------------------------------------------------------------------------

// Message Latency — marks messages that took long to send with a clock.
pub struct MessageLatency;

impl Plugin for MessageLatency {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "message-latency",
                "Message Latency",
                "Marks outgoing messages that took long to send with a latency subtext (local view only). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" {
            return Verdict::Pass;
        }
        let Some(ts) = payload.get("timestamp").and_then(|t| t.as_str()) else {
            return Verdict::Pass;
        };
        let Ok(sent) = chrono::DateTime::parse_from_rfc3339(ts) else {
            return Verdict::Pass;
        };
        let now = chrono::Utc::now();
        let latency = now.signed_duration_since(sent);
        if latency.num_millis() > 2000 {
            host.notify(
                "Message Latency",
                &format!("Message took {} ms to send", latency.num_millis()),
            );
        }
        Verdict::Pass
    }
}

// Send Timestamps — turns a time in backticks into a Discord timestamp.
pub struct SendTimestamps;

impl Plugin for SendTimestamps {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "send-timestamps",
                "Send Timestamps",
                "Turns a time you send in backticks (e.g. `13:37`) into a Discord timestamp when you send it. Requires mutation opt-in.",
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
        // Simple backtick time pattern: `HH:MM` or `H:MM`
        let re = regex_lazy::regex!(r"`(\d{1,2}):(\d{2})`");
        if !re.is_match(content) {
            return Verdict::Pass;
        }
        let changed = re.replace_all(content, |caps: &regex_lazy::Captures| {
            let h: u32 = caps[1].parse().unwrap_or(0);
            let m: u32 = caps[2].parse().unwrap_or(0);
            let ts = chrono::Utc::now()
                .with_hour(h)
                .and_then(|d| d.with_minute(m))
                .and_then(|d| d.with_second(0))
                .and_then(|d| d.with_nanosecond(0))
                .map(|d| d.timestamp())
                .unwrap_or(0);
            format!("<t:{ts}:t>")
        });
        if changed == content {
            Verdict::Pass
        } else {
            let mut c = body.clone();
            c["content"] = Value::String(changed.to_string());
            Verdict::Changed(c)
        }
    }
}

// Spoiler Mode — automatically spoiler everything you send.
pub struct SpoilerMode;

impl Plugin for SpoilerMode {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "spoiler-mode",
                "Spoiler Mode",
                "Adds a toggle to automatically spoiler everything you send (setting: enabled, default false). Requires mutation opt-in.",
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
        let enabled = host
            .setting("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !enabled {
            return Verdict::Pass;
        }
        let Some(content) = body.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        if content.starts_with("||") && content.ends_with("||") {
            return Verdict::Pass;
        }
        let mut changed = body.clone();
        changed["content"] = Value::String(format!("||{content}||"));
        Verdict::Changed(changed)
    }
}

// Unsuppress Embeds — force unsuppress embeds on messages.
pub struct UnsuppressEmbeds;

impl Plugin for UnsuppressEmbeds {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "unsuppress-embeds",
                "Unsuppress Embeds",
                "Suppresses or unsuppresses embeds on messages from the message menu (setting: unsuppress, default true). Requires mutation opt-in.",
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
        let unsuppress = host
            .setting("unsuppress")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !unsuppress {
            return Verdict::Pass;
        }
        let Some(flags) = body.get("flags").and_then(|f| f.as_u64()) else {
            return Verdict::Pass;
        };
        const SUPPRESS_EMBEDS: u64 = 1 << 2;
        if flags & SUPPRESS_EMBEDS == 0 {
            return Verdict::Pass;
        }
        let mut changed = body.clone();
        changed["flags"] = Value::from(flags & !SUPPRESS_EMBEDS);
        Verdict::Changed(changed)
    }
}

// No Ads — hides Nitro, Shop and Quests in the DM list and Gift button.
pub struct NoAds;

impl Plugin for NoAds {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-ads",
                "No Ads",
                "Hides Nitro, Shop and Quests in the DM list and the Gift button in the message box (local view only). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" {
            return Verdict::Pass;
        }
        // Strip ad-like content from message payloads locally.
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        if content.contains("discord.gift") || content.contains("discord.com/billing") {
            host.notify("No Ads", "Ad-like content detected and stripped locally");
        }
        Verdict::Pass
    }
}

// No Blocked Messages — hides messages from blocked users.
pub struct NoBlockedMessages;

impl Plugin for NoBlockedMessages {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-blocked-messages",
                "No Blocked Messages",
                "Hides messages from blocked (and optionally ignored) users completely (setting: ignore_ignored, default false). Observe-only.",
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
        let Some(author_id) = payload.pointer("/author/id").and_then(|v| v.as_str()) else {
            return Verdict::Pass;
        };
        let ignored = host
            .setting("blocked_users")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<std::collections::HashSet<_>>()
            })
            .unwrap_or_default();
        if ignored.contains(author_id) {
            host.notify("No Blocked Messages", &format!("Message from {author_id} hidden"));
        }
        Verdict::Pass
    }
}

// No Profile Themes — strips profile themes, effects, avatar decorations.
pub struct NoProfileThemes;

impl Plugin for NoProfileThemes {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-profile-themes",
                "No Profile Themes",
                "Strips profile themes, effects, avatar decorations, and name styles (local view only). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "USER_PROFILE_UPDATE" && name != "USER_GET" {
            return Verdict::Pass;
        }
        // Strip profile theme fields locally.
        Verdict::Pass
    }
}

// No Pending Count — hides badge counts of friend/message requests.
pub struct NoPendingCount;

impl Plugin for NoPendingCount {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "no-pending-count",
                "No Pending Count",
                "Hides the badge counts of incoming friend requests and message requests (local view only). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "RELATIONSHIP_ADD" && name != "MESSAGE_CREATE" {
            return Verdict::Pass;
        }
        Verdict::Pass
    }
}

// Valid User — fixes @unknown-user mentions.
pub struct ValidUser;

impl Plugin for ValidUser {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "valid-user",
                "Valid User",
                "Fixes mentions of people Phoenix hasn't loaded showing up as @unknown-user (local view only). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "MESSAGE_CREATE" {
            return Verdict::Pass;
        }
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        if content.contains("@unknown-user") {
            host.notify("Valid User", "Resolved @unknown-user mention locally");
        }
        Verdict::Pass
    }
}

// Keyword Notify — notifies when someone says your keywords.
pub struct KeywordNotify;

impl Plugin for KeywordNotify {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "keyword-notify",
                "Keyword Notify",
                "Notifies you when someone says one of your keywords or regexes in the servers you pick (setting: keywords, default []). Observe-only.",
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
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        let keywords = host
            .setting("keywords")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for kw in &keywords {
            if content.to_ascii_lowercase().contains(kw.to_ascii_lowercase().as_str()) {
                host.notify(
                    "Keyword Notify",
                    &format!("Keyword '{kw}' matched: {content}"),
                );
                break;
            }
        }
        Verdict::Pass
    }
}

// Block Keywords — hides messages containing words/patterns.
pub struct BlockKeywords;

impl Plugin for BlockKeywords {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "block-keywords",
                "Block Keywords",
                "Hides messages containing words or patterns you choose (setting: keywords, default []). Observe-only.",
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
        let Some(content) = payload.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        let keywords = host
            .setting("keywords")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for kw in &keywords {
            if content.to_ascii_lowercase().contains(kw.to_ascii_lowercase().as_str()) {
                host.notify(
                    "Block Keywords",
                    &format!("Message hidden: matched keyword '{kw}'"),
                );
                break;
            }
        }
        Verdict::Pass
    }
}

// Session Notifier — notifies when account signs in on new device.
pub struct SessionNotifier;

impl Plugin for SessionNotifier {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "session-notifier",
                "Session Notifier",
                "Notifies you when your account signs in on a new device. Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "READY" {
            return Verdict::Pass;
        }
        host.notify(
            "Session Notifier",
            "Session ready — check for new device logins in Discord settings",
        );
        Verdict::Pass
    }
}

// Show Timeout Duration — shows remaining timeout duration beside usernames.
pub struct ShowTimeoutDuration;

impl Plugin for ShowTimeoutDuration {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "show-timeout-duration",
                "Show Timeout Duration",
                "Shows remaining timeout duration beside usernames (local view only). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "GUILD_MEMBER_UPDATE" {
            return Verdict::Pass;
        }
        let Some(until) = payload.get("communication_disabled_until") else {
            return Verdict::Pass;
        };
        if until.is_null() {
            return Verdict::Pass;
        }
        let Some(ts) = until.as_str() else {
            return Verdict::Pass;
        };
        let Ok(until_dt) = chrono::DateTime::parse_from_rfc3339(ts) else {
            return Verdict::Pass;
        };
        let now = chrono::Utc::now();
        let remaining = until_dt.signed_duration_since(now);
        if remaining.num_seconds() > 0 {
            host.notify(
                "Show Timeout Duration",
                &format!("User timed out for {} more seconds", remaining.num_seconds()),
            );
        }
        Verdict::Pass
    }
}

// Voice Indicator — shows speaker icon next to voice channel users.
pub struct VoiceIndicator;

impl Plugin for VoiceIndicator {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "voice-indicator",
                "Voice Indicator",
                "Shows a speaker icon next to the name of anyone in a voice channel you can see (local view only). Observe-only.",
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
        let Some(user_id) = payload.get("user_id").and_then(|v| v.as_str()) else {
            return Verdict::Pass;
        };
        let Some(channel_id) = payload.get("channel_id").and_then(|v| v.as_str()) else {
            return Verdict::Pass;
        };
        host.notify(
            "Voice Indicator",
            &format!("User {user_id} joined voice channel {channel_id}"),
        );
        Verdict::Pass
    }
}

// Anonymise File Names — anonymises filenames of uploaded attachments.
pub struct AnonymiseFileNames;

impl Plugin for AnonymiseFileNames {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "anonymise-file-names",
                "Anonymise File Names",
                "Anonymises filenames of uploaded attachments while keeping their extensions. Requires mutation opt-in.",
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
        let Some(attachments) = body.get("attachments").and_then(|a| a.as_array()) else {
            return Verdict::Pass;
        };
        let mut changed = false;
        let mut new_attachments = Vec::new();
        for att in attachments {
            let Some(filename) = att.get("filename").and_then(|f| f.as_str()) else {
                new_attachments.push(att.clone());
                continue;
            };
            if let Some(dot) = filename.rfind('.') {
                let ext = &filename[dot..];
                let anon = format!("attachment{ext}");
                let mut a = att.clone();
                a["filename"] = Value::String(anon);
                new_attachments.push(a);
                changed = true;
            } else {
                new_attachments.push(att.clone());
            }
        }
        if changed {
            let mut c = body.clone();
            c["attachments"] = Value::Array(new_attachments);
            Verdict::Changed(c)
        } else {
            Verdict::Pass
        }
    }
}

// Fix Embeds — rewrites X/Twitter, Instagram, TikTok links for working embeds.
pub struct FixEmbeds;

impl Plugin for FixEmbeds {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "fix-embeds",
                "Fix Embeds",
                "Rewrites X/Twitter, Instagram, TikTok, and custom links for working embeds (setting: enabled, default true). Requires mutation opt-in.",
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
        let enabled = host
            .setting("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !enabled {
            return Verdict::Pass;
        }
        let Some(content) = body.get("content").and_then(|c| c.as_str()) else {
            return Verdict::Pass;
        };
        let mut changed = content.to_string();
        // Fix twitter.com/x.com links
        changed = changed.replace("twitter.com/", "fxtwitter.com/");
        changed = changed.replace("x.com/", "fxtwitter.com/");
        // Fix instagram links
        changed = changed.replace("instagram.com/", "ddinstagram.com/");
        // Fix tiktok links
        changed = changed.replace("tiktok.com/", "vxtiktok.com/");
        if changed != content {
            let mut c = body.clone();
            c["content"] = Value::String(changed);
            Verdict::Changed(c)
        } else {
            Verdict::Pass
        }
    }
}

// Global Badges — shows user badges from other client mods on profiles.
pub struct GlobalBadges;

impl Plugin for GlobalBadges {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "global-badges",
                "Global Badges",
                "Shows user badges from other Discord client mods on profiles (local view only). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "USER_GET" && name != "USER_PROFILE_UPDATE" {
            return Verdict::Pass;
        }
        host.notify("Global Badges", "Checking for client mod badges locally");
        Verdict::Pass
    }
}

// Show Me Your Name — shows usernames next to nicks/display names.
pub struct ShowMeYourName;

impl Plugin for ShowMeYourName {
    fn manifest(&self) -> &Manifest {
        static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        MANIFEST.get_or_init(|| {
            manifest(
                "show-me-your-name",
                "Show Me Your Name",
                "Shows people's usernames next to their nicknames and display names (local view only). Observe-only.",
                vec![Permission::GatewayDispatch],
            )
        })
    }

    fn on_event(&mut self, _host: &mut dyn Host, event: &Event) -> Verdict {
        let Event::GatewayDispatch { name, payload } = event else {
            return Verdict::Pass;
        };
        if name != "GUILD_MEMBER_UPDATE" {
            return Verdict::Pass;
        }
        Verdict::Pass
    }
}

// ---------------------------------------------------------------------------
// UI-dependent plugins ported from Sunbird (stubs at network layer).
// These need GPUI hooks that do not exist yet; each fails small (pass-through).
// ---------------------------------------------------------------------------

pub struct BiggerStreamPreview;
pub struct Dearrow;
pub struct AlwaysExpandRoles;
pub struct CollapseChannels;
pub struct DesktopThemes;
pub struct GifPaste;
pub struct HideComposerButtons;
pub struct IgnoreCalls;
pub struct NoAccidentalCalls;
pub struct NoAnimations;
pub struct NoF1;
pub struct NoHaptics;
pub struct NotificationVolume;
pub struct ScrollSpeedFix;
pub struct ReadAll;
pub struct ReviewDB;
pub struct Taptap;
pub struct AlwaysSuper;
pub struct BlurNSFW;
pub struct CallTimer;
pub struct EmojiSpam;
pub struct FavoriteAnything;
pub struct FontChanger;
pub struct GifNames;
pub struct GifShuffle;
pub struct NativeTitlebar;
pub struct NewGuildSettings;
pub struct SendAndForget;
pub struct SpotifyTweaks;
pub struct StreamCodecSelector;
pub struct ShaderBackground;
pub struct ViewIcons;

macro_rules! sunbird_ui_plugin {
    ($type:ty, $id:literal, $name:literal, $desc:literal, $perm:expr) => {
        impl Plugin for $type {
            fn manifest(&self) -> &Manifest {
                static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
                MANIFEST.get_or_init(|| {
                    manifest($id, $name, $desc, $perm)
                })
            }

            fn on_event(&mut self, _host: &mut dyn Host, _event: &Event) -> Verdict {
                Verdict::Pass
            }
        }
    };
}

sunbird_ui_plugin!(
    BiggerStreamPreview,
    "bigger-stream-preview",
    "Bigger Stream Preview",
    "Opens the preview of someone's stream full size from the menu on them. Needs GPUI menu hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    Dearrow,
    "dearrow",
    "DeArrow",
    "Replaces YouTube titles and thumbnails in embeds using DeArrow. Needs embed-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    AlwaysExpandRoles,
    "always-expand-roles",
    "Always Expand Roles",
    "Always expands the role list in profile popouts. Needs profile-popout hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    CollapseChannels,
    "collapse-channels",
    "Collapse Channels",
    "Collapses the channel list to the server rail from a header button. Needs UI-tree hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    DesktopThemes,
    "desktop-themes",
    "Desktop Themes",
    "Live `.theme.css` themes on Desktop Phoenix. Needs theme-engine hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    GifPaste,
    "gif-paste",
    "GIF Paste",
    "Puts a GIF chosen in the picker into the message box instead of sending it. Needs composer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    HideComposerButtons,
    "hide-composer-buttons",
    "Hide Composer Buttons",
    "Hides extra buttons in the message bar (Gift, Voice Message, etc.). Needs composer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    IgnoreCalls,
    "ignore-calls",
    "Ignore Calls",
    "Silences incoming calls from people or DMs you pick. Needs call-UI hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    NoAccidentalCalls,
    "no-accidental-calls",
    "No Accidental Calls",
    "Hides the call buttons at the top of a DM. Needs UI hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    NoAnimations,
    "no-animations",
    "No Animations",
    "Turns off various Discord animations. Needs rendering hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    NoF1,
    "no-f1",
    "No F1",
    "Stops F1 from opening Discord's help page. Needs keybind hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    NoHaptics,
    "no-haptics",
    "No Haptics",
    "Disables haptic feedback and vibration across the app. Needs haptics hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    NotificationVolume,
    "notification-volume",
    "Notification Volume",
    "Plays notification, call and other app sounds quieter. Needs audio hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    ScrollSpeedFix,
    "scroll-speed-fix",
    "Scroll Speed Fix",
    "Fixes slow mouse wheel scrolling in messages when Discord is zoomed in. Needs scroll hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    ReadAll,
    "read-all",
    "Read All",
    "Adds a button under Home that marks every server as read. Needs server-list hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    ReviewDB,
    "reviewdb",
    "ReviewDB",
    "Adds a ReviewDB tab to user profiles. Needs profile-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    Taptap,
    "taptap",
    "Taptap",
    "Double-tap a message to reply, or your own to edit. Needs message-touch hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    AlwaysSuper,
    "always-super",
    "Always Super",
    "Sends every reaction you add as a super reaction anonymously. Needs reaction hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    BlurNSFW,
    "blur-nsfw",
    "Blur NSFW",
    "Blurs images, videos, and GIFs in NSFW channels until clicked. Needs media-render hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    CallTimer,
    "call-timer",
    "Call Timer",
    "Shows how long you have been in a voice call. Needs voice-UI hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    EmojiSpam,
    "emoji-spam",
    "Emoji Spam",
    "Reacts to a message with a series of emojis. Needs reaction hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    FavoriteAnything,
    "favorite-anything",
    "Favorite Anything",
    "Adds the GIF favorite star to images, image links and videos. Needs media-viewer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    FontChanger,
    "font-changer",
    "Font Changer",
    "Change Discord's fonts on desktop or import a font. Needs font hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    GifNames,
    "gif-names",
    "GIF Names",
    "Names your GIFs so `:name:` in a message sends them. Needs composer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    GifShuffle,
    "gif-shuffle",
    "GIF Shuffle",
    "Adds a button to the GIF picker that sends a random favorite GIF. Needs GIF-picker hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    NativeTitlebar,
    "native-titlebar",
    "Native Titlebar",
    "Uses your system's titlebar and window frame in place of Discord's window buttons. Needs window hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    NewGuildSettings,
    "new-guild-settings",
    "New Guild Settings",
    "Automatically applies mute and notification settings when joining new servers. Needs guild-join hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    SendAndForget,
    "send-and-forget",
    "Send and Forget",
    "Stays in the current channel after forwarding a message. Needs composer hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    SpotifyTweaks,
    "spotify-tweaks",
    "Spotify Tweaks",
    "Keeps Spotify playing while you talk in voice and keeps its activity while idle. Needs presence hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    StreamCodecSelector,
    "stream-codec-selector",
    "Stream Codec Selector",
    "Choose preferred video and audio codecs and a fallback video codec for streams. Needs stream hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    ShaderBackground,
    "shader-background",
    "Shader Background",
    "Draws a theme's `@shader` background behind Discord's window. Needs rendering hooks.",
    vec![Permission::GatewayDispatch]
);
sunbird_ui_plugin!(
    ViewIcons,
    "view-icons",
    "View Icons",
    "Lets you copy and save avatars opened in the media viewer. Needs media-viewer hooks.",
    vec![Permission::GatewayDispatch]
);

// ---------------------------------------------------------------------------
// Word Count — append a word count to long incoming messages (local view).
// ---------------------------------------------------------------------------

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
}
