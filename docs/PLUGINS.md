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
| QuickReply | — | Impossible (network) | Needs a composer keybind hook; no GPUI composer locator exists yet. |
| QuickMention | — | Impossible (network) | Needs composer mention insertion; UI-layer blocked. |
| RelationshipNotifier | `relationship-notifier` | Done | Notifies on friend presence/status changes via gateway events. |
| GameActivityToggle | `game-activity-toggle` | Done | Strips `activities` from outgoing presence updates. |
| Unindent | `unindent` | Done | Removes leading indentation from outgoing message lines. |
| FakeNitro | — | Impossible (network) | Emoji/sticker substitution is client-side rendering; needs composer/emoji-picker UI hooks. |
| PermissionsViewer | — | Impossible (network) | Renders channel permission matrices in the client UI; needs a GPUI surface. |
| ViewRaw | `view-raw` | Planned | Logs raw (sanitized) payloads locally for debugging. |
| Translate | — | Planned | Needs a user-configured translation provider; the plugin host has no HTTP access by design. |
| ShikiCodeblocks | — | Impossible (network) | Code highlighting is message rendering; Phoenix GPUI has no CSS/DOM surface for it. |
| CtrlEnterSend | — | Impossible (network) | Keybind behavior lives in the composer; UI-layer blocked. |
| TypingTweaks | `typing-tweaks` | Done | Throttles outgoing typing indicators (per-channel, setting: minIntervalSec). |
| NoTypingAnimation | — | Impossible (network) | Animates the typing-indicator UI; rendering-only. |
| AddAttachments | — | Impossible (network) | File picking/upload construction lives in the composer/UI; proxy only sees JSON. |
| MessageClickActions | — | Impossible (network) | Click handling is client UI; no locator yet. |
| ComposerSelect | — | Impossible (network) | Composer component selection is UI-layer only. |

## Phase 3 — UI plugins

All UI plugins are **Planned** pending per-build GPUI locators (the
loader currently has theme/settings spikes for the pinned build only;
a missing locator disables that one feature and never crashes Phoenix):
ImageZoom, PinDMs, SpotifyControls, QuestMaster, AlwaysAnimate,
ShowHiddenChannels, MemberCount, TypingIndicator,
ReadAllNotificationsButton, FriendsSince, PlatformIndicators,
Decor / profile customization (client-side only).

## Built-in extras (Kryvcord originals)

| Plugin | Kryvcord id | Status | Notes |
|---|---|---|---|
| Word Count | `word-count` | Done | Appends a word-count subtext to long incoming messages (local view only). |
