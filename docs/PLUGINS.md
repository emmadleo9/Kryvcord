# Kryvcord plugin status

Every plugin name below is feature inspiration only; all implementations
are written from scratch for Kryvcord's network/GPUI architecture.

Status meanings:

- **Done** — implemented, tested, works on Phoenix today.
- **Partial** — core behavior works at the layer available now; a named
  piece needs the in-process UI layer.
- **Planned** — implementation is possible but not built yet.
- **Impossible (network)** — cannot work through the local proxy; needs a
  Phoenix GPUI/composer locator that does not exist yet (fails small when
  it arrives). Reason given per plugin.

Security invariants for every row: plugins never see credentials
(Authorization header and sensitive JSON keys are stripped before
dispatch), and no plugin can mutate traffic (`Changed`/`Drop`/`Reply`)
without the explicit per-plugin opt-in
`kryvcord plugins allow-mutation <id>` (default deny).

## Phase 2 — network plugins

| Plugin | Kryvcord id | Status | Notes |
|---|---|---|---|
| NoTrack | `no-telemetry` | Done | Answers analytics/science endpoints locally with 204. |
| SilentTyping | `silent-typing` | Done | Drops outgoing `POST .../typing`. |
| SilentMessageToggle | `silent-message-toggle` | Done | Sets SUPPRESS_NOTIFICATIONS flag on outgoing messages (setting: silent). |
| MessageLogger | `message-logger` | Partial | Stores deleted/edited messages locally (plugin KV + notify), oldest-evicted cap; red-tint in-place rendering needs UI layer. |
| ClearURLs | `clear-urls` | Done | Strips tracking query params from message links. |
| TextReplace | `text-replace` | Done | User find/replace rules on outgoing message text. |
| NoReplyMention | `no-reply-mention` | Done | Sets `allowed_mentions.replied_user=false` on outgoing replies. |
| ReplyTimestamp | `reply-timestamp` | Partial | Annotates replies with a timestamp subtext locally; hover UI needs UI layer. |
| QuickReply | `quick-reply` | Impossible (network) | Needs a composer keybind hook; no GPUI composer locator exists yet. Registered as pass-through stub. |
| QuickMention | `quick-mention` | Impossible (network) | Needs composer mention insertion; UI-layer blocked. Registered as pass-through stub. |
| RelationshipNotifier | `relationship-notifier` | Done | Notifies on friend presence/status changes via gateway events. |
| GameActivityToggle | `game-activity-toggle` | Done | Strips `activities` from outgoing presence updates. |
| Unindent | `unindent` | Done | Removes leading indentation from outgoing message lines. |
| FakeNitro | `fake-nitro` | Impossible (network) | Emoji/sticker substitution is client-side rendering; needs composer/emoji-picker UI hooks. Registered as pass-through stub. |
| PermissionsViewer | `permissions-viewer` | Impossible (network) | Renders channel permission matrices in the client UI; needs a GPUI surface. Registered as pass-through stub. |
| ViewRaw | `view-raw` | Done | Logs sanitized gateway payloads locally for debugging. |
| Translate | `translate` | Planned | Observe-only until a translation provider is configured AND the host grants network permission (not available in v0.1). Registered as pass-through stub. |
| ShikiCodeblocks | `shiki-codeblocks` | Impossible (network) | Code highlighting is message rendering; Phoenix GPUI has no CSS/DOM surface for it. Registered as pass-through stub. |
| CtrlEnterSend | `ctrl-enter-send` | Impossible (network) | Keybind behavior lives in the composer; UI-layer blocked. Registered as pass-through stub. |
| TypingTweaks | `typing-tweaks` | Done | Throttles outgoing typing indicators (per-channel, setting: minIntervalSec). |
| NoTypingAnimation | `no-typing-animation` | Impossible (network) | Animates the typing-indicator UI; rendering-only. Registered as pass-through stub. |
| AddAttachments | `add-attachments` | Impossible (network) | File picking/upload construction lives in the composer/UI; proxy only sees JSON. Registered as pass-through stub. |
| MessageClickActions | `message-click-actions` | Impossible (network) | Click handling is client UI; no locator yet. Registered as pass-through stub. |
| ComposerSelect | `composer-select` | Impossible (network) | Composer component selection is UI-layer only. Registered as pass-through stub. |

## Phase 2b — Sunbird network plugins (real logic)

These operate on REST/Gateway JSON payloads through the proxy and are tested.
Mutations (`Changed`/`Drop`) require the per-plugin opt-in
(`kryvcord plugins allow-mutation <id>`, default deny). Effects that are
fundamentally visual (badges, icons, hover states) are implemented as data
sanitization/observation and are marked Partial.

| Plugin | Kryvcord id | Status | Notes |
|---|---|---|---|
| MessageLatency | `message-latency` | Done | Logs REST round-trip and READY latencies (observe-only). |
| SendTimestamps | `send-timestamps` | Done | Annotates outgoing MESSAGE_CREATE sends; setting `append` also appends to text. |
| SpoilerMode | `spoiler-mode` | Partial | Detects/logs `||...||` spoilers; visual hiding needs UI. |
| UnsuppressEmbeds | `unsuppress-embeds` | Partial | Flags suppressed-looking embeds (media, no text) and logs; removal needs UI. |
| NoAds | `no-ads` | Done | Removes ad/campaign/promotion fields from responses and payloads. |
| NoBlockedMessages | `no-blocked-messages` | Partial | Logs any blocked-related message fields that leak through. |
| NoProfileThemes | `no-profile-themes` | Done | Removes theme/accent fields from user objects in responses and payloads. |
| NoPendingCount | `no-pending-count` | Done | Zeroes pending-count fields in responses and payloads. |
| ValidUser | `valid-user` | Partial | Logs verified/system flags; setting `inject` adds a marker field (badge rendering needs UI). |
| KeywordNotify | `keyword-notify` | Done | Notifies when message content matches `keywords` (setting: keywords = [str]). |
| BlockKeywords | `block-keywords` | Done | Drops messages whose content matches `keywords` (mutation-gated). |
| SessionNotifier | `session-notifier` | Partial | Logs READY/session-id changes; new-device detection needs session events not exposed at the network layer. |
| ShowTimeoutDuration | `show-timeout-duration` | Partial | Counts/logs timeout/expiration fields on users/channels. |
| VoiceIndicator | `voice-indicator` | Partial | Logs VOICE_STATE_UPDATE channel/user activity; indicator UI needs UI. |
| AnonymiseFileNames | `anonymise-file-names` | Done | Renames outgoing attachment filenames to generic; logs incoming ones. |
| FixEmbeds | `fix-embeds` | Done | Removes empty/broken embeds from responses and payloads. |
| GlobalBadges | `global-badges` | Partial | Injects a `kryvcord_badge` field when `badge` is set (badge rendering needs UI). |
| ShowMeYourName | `show-me-your-name` | Partial | Logs names; setting `forceUsername` strips `global_name` to force the username. |

## Phase 3 — UI plugins

All UI plugins need per-build GPUI locators that do not exist yet. They are
registered as pass-through stubs at the network layer (fail small: pass
traffic through unchanged, log nothing). Each is **Planned** pending the
in-process UI layer; a missing locator disables that one feature and never
crashes Phoenix.

| Plugin | Kryvcord id | Status | Notes |
|---|---|---|---|
| ImageZoom | `image-zoom` | Planned | Zooms images inline — needs message-render surface hooks. |
| PinDMs | `pin-dms` | Planned | Pins direct-message threads — needs GPUI surface access. |
| SpotifyControls | `spotify-controls` | Planned | Adds Spotify playback controls to the client UI — needs a GPUI panel. |
| QuestMaster | `quest-master` | Planned | Tracks Discord quests locally — needs quest-event parsing and UI surface. |
| AlwaysAnimate | `always-animate` | Planned | Forces animated emoji/sticker playback — needs rendering hooks. |
| ShowHiddenChannels | `show-hidden-channels` | Planned | Reveals hidden channels in the server list — needs UI-tree hooks. |
| MemberCount | `member-count` | Planned | Shows member counts in channel/sidebar — needs UI-tree hooks. |
| TypingIndicator | `typing-indicator` | Planned | Custom typing-indicator UI — needs composer/canvas hooks. |
| ReadAllNotificationsButton | `read-all-notifications-button` | Planned | Adds a mark-all-read button — needs notification-center UI surface. |
| FriendsSince | `friends-since` | Planned | Shows friendship dates on user profiles — needs profile-render hooks. |
| PlatformIndicators | `platform-indicators` | Planned | Shows device/platform badges next to users — needs presence-render hooks. |
| Decor | `decor` | Planned | Client-side profile decoration (colors, badges) — needs profile-render hooks. |

## Built-in extras (Kryvcord originals)

| Plugin | Kryvcord id | Status | Notes |
|---|---|---|---|
| Word Count | `word-count` | Done | Appends a word-count subtext to long incoming messages (local view only). |
