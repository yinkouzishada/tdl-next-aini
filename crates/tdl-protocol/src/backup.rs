//! Structured, full-fidelity chat backup extraction (for the desktop backup/export UI).
//!
//! Unlike the slim `chat export` format (which feeds `dl -f`), backup records keep
//! sender keys, service messages, forwards, formatting entities, poll/contact/location
//! metadata and the raw [`MediaSummary`] needed to download attachments later.

use std::collections::BTreeMap;

use grammers_tl_types as tl;
use serde::{Deserialize, Serialize};

use crate::fileref::{
    extract_media, from_tl_entities, resolve_tl_message_peer, tl_peer_key,
};
use crate::session::TdlSession;
use crate::types::{MediaSummary, MessageEntityData, OriginRef, PeerIdKind, PeerRefData};

fn is_false(value: &bool) -> bool {
    !*value
}

/// One sender (user, bot, group, supergroup or channel) referenced by backup messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupSender {
    /// Stable key: `user:<id>`, `chat:<id>` or `channel:<id>`.
    pub key: String,
    /// `user` | `bot` | `group` | `supergroup` | `channel`
    pub kind: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_bot: bool,
}

/// Where a forwarded message came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupForward {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_post: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_author: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupPollOption {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voters: Option<i32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub chosen: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub correct: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupPoll {
    pub question: String,
    pub options: Vec<BackupPollOption>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub quiz: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub multiple_choice: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_voters: Option<i32>,
}

/// Media metadata for one backup message.
///
/// `kind` is one of: `photo`, `video`, `round_video`, `gif`, `sticker`, `voice`, `audio`,
/// `file`, `webpage`, `location`, `contact`, `venue`, `poll`, `dice`.
/// Only file-backed kinds (photo/video/round_video/gif/sticker/voice/audio/file) carry the
/// downloadable [`MediaSummary`] on [`BackupMessage::download`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BackupMedia {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performer: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_thumbnail: bool,
    /// Relative path of the downloaded file (filled in by the engine after download).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webpage_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webpage_site_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webpage_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webpage_description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_first_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_last_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub venue_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub venue_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub venue_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<BackupPoll>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dice_emoticon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dice_value: Option<i32>,
}

/// One message (regular or service) in a backup page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupMessage {
    pub id: i32,
    /// `message` or `service`.
    pub kind: String,
    pub date: i32,
    /// Sender key (`user:<id>` etc.); `None` for anonymous channel posts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_id: Option<String>,
    /// Display name resolved by the engine renderer; left empty while scanning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_author: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<MessageEntityData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_top_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grouped_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwards: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_date: Option<i32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub silent: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub noforwards: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwarded_from: Option<BackupForward>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<BackupMedia>,
    /// Raw media descriptor used by the engine to download the attachment; not serialized.
    #[serde(skip)]
    pub download: Option<MediaSummary>,
}

/// One `messages.getHistory` page in backup form.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BackupPage {
    pub messages: Vec<BackupMessage>,
    pub senders: Vec<BackupSender>,
    /// ID of the last raw entry on the page (even if it was filtered out); 0 when empty.
    pub raw_last_id: i32,
}

fn peer_key(peer: &tl::enums::Peer) -> String {
    match peer {
        tl::enums::Peer::User(u) => format!("user:{}", u.user_id),
        tl::enums::Peer::Chat(c) => format!("chat:{}", c.chat_id),
        tl::enums::Peer::Channel(c) => format!("channel:{}", c.channel_id),
    }
}

fn display_name(
    first: Option<&str>,
    last: Option<&str>,
    username: Option<&str>,
    fallback_prefix: &str,
    id: i64,
) -> String {
    let name = [first.unwrap_or(""), last.unwrap_or("")]
        .join(" ")
        .trim()
        .to_string();
    if !name.is_empty() {
        name
    } else if let Some(username) = username.filter(|u| !u.is_empty()) {
        format!("@{username}")
    } else {
        format!("{fallback_prefix} {id}")
    }
}

fn collect_senders(
    users: &[tl::enums::User],
    chats: &[tl::enums::Chat],
) -> BTreeMap<String, BackupSender> {
    let mut map = BTreeMap::new();
    for user in users {
        if let tl::enums::User::User(u) = user {
            let username = u.username.clone().filter(|s| !s.is_empty());
            let name = display_name(
                u.first_name.as_deref(),
                u.last_name.as_deref(),
                username.as_deref(),
                "用户",
                u.id,
            );
            map.insert(
                format!("user:{}", u.id),
                BackupSender {
                    key: format!("user:{}", u.id),
                    kind: if u.bot { "bot".into() } else { "user".into() },
                    name,
                    username,
                    is_bot: u.bot,
                },
            );
        }
    }
    for chat in chats {
        match chat {
            tl::enums::Chat::Chat(c) => {
                map.insert(
                    format!("chat:{}", c.id),
                    BackupSender {
                        key: format!("chat:{}", c.id),
                        kind: "group".into(),
                        name: c.title.clone(),
                        username: None,
                        is_bot: false,
                    },
                );
            }
            tl::enums::Chat::Channel(c) if !c.min => {
                let username = c
                    .username
                    .clone()
                    .or_else(|| {
                        c.usernames.as_ref().and_then(|list| list.first()).map(|entry| {
                            let tl::enums::Username::Username(u) = entry;
                            u.username.clone()
                        })
                    })
                    .filter(|s| !s.is_empty());
                map.insert(
                    format!("channel:{}", c.id),
                    BackupSender {
                        key: format!("channel:{}", c.id),
                        kind: if c.broadcast { "channel".into() } else { "supergroup".into() },
                        name: c.title.clone(),
                        username,
                        is_bot: false,
                    },
                );
            }
            _ => {}
        }
    }
    map
}

fn text_with_entities(value: &tl::enums::TextWithEntities) -> String {
    match value {
        tl::enums::TextWithEntities::Entities(text) => text.text.clone(),
    }
}

fn geo_coords(geo: &tl::enums::GeoPoint) -> Option<(f64, f64)> {
    match geo {
        tl::enums::GeoPoint::Point(point) => Some((point.lat, point.long)),
        tl::enums::GeoPoint::Empty => None,
    }
}

fn build_media(
    media: &tl::enums::MessageMedia,
    origin: OriginRef,
) -> Option<(BackupMedia, Option<MediaSummary>)> {
    match media {
        tl::enums::MessageMedia::Photo(_) => {
            let summary = extract_media(media, origin)?;
            let backup = BackupMedia {
                kind: "photo".into(),
                file_name: summary.file_name.clone(),
                mime_type: summary.mime_type.clone(),
                size: summary.size,
                has_thumbnail: summary.thumbnail.is_some(),
                ..Default::default()
            };
            Some((backup, Some(summary)))
        }
        tl::enums::MessageMedia::Document(wrapped) => {
            let Some(tl::enums::Document::Document(doc)) = &wrapped.document else {
                return None;
            };
            let summary = extract_media(media, origin)?;
            let mut is_sticker = false;
            let mut is_animated = false;
            for attr in &doc.attributes {
                match attr {
                    tl::enums::DocumentAttribute::Sticker(_) => is_sticker = true,
                    tl::enums::DocumentAttribute::Animated => is_animated = true,
                    _ => {}
                }
            }
            let video = summary.video_meta.as_ref();
            let audio = summary.audio_meta.as_ref();
            let kind = if is_sticker {
                "sticker"
            } else if is_animated {
                "gif"
            } else if let Some(v) = video {
                if v.round_message { "round_video" } else { "video" }
            } else if let Some(a) = audio {
                if a.voice { "voice" } else { "audio" }
            } else {
                // Some documents (and mock seeds) only carry a MIME type without the
                // matching DocumentAttribute; keep the export classification MIME-aware.
                let mime = summary.mime_type.as_deref().unwrap_or("");
                if mime.len() >= 6 && mime[..6].eq_ignore_ascii_case("video/") {
                    "video"
                } else if mime.len() >= 6 && mime[..6].eq_ignore_ascii_case("audio/") {
                    "audio"
                } else {
                    "file"
                }
            };
            let backup = BackupMedia {
                kind: kind.into(),
                file_name: summary.file_name.clone(),
                mime_type: summary.mime_type.clone(),
                size: summary.size,
                width: video.map(|v| v.width),
                height: video.map(|v| v.height),
                duration_ms: video
                    .map(|v| v.duration_ms)
                    .or_else(|| audio.map(|a| (a.duration_secs.max(0) as u64) * 1000)),
                title: audio.and_then(|a| a.title.clone()),
                performer: audio.and_then(|a| a.performer.clone()),
                has_thumbnail: summary.thumbnail.is_some(),
                ..Default::default()
            };
            Some((backup, Some(summary)))
        }
        tl::enums::MessageMedia::WebPage(wrapped) => match &wrapped.webpage {
            tl::enums::WebPage::Page(page) => Some((
                BackupMedia {
                    kind: "webpage".into(),
                    webpage_url: Some(page.url.clone()),
                    webpage_site_name: page.site_name.clone(),
                    webpage_title: page.title.clone(),
                    webpage_description: page.description.clone(),
                    ..Default::default()
                },
                None,
            )),
            _ => None,
        },
        tl::enums::MessageMedia::Geo(geo) => {
            let (lat, lon) = geo_coords(&geo.geo)?;
            Some((
                BackupMedia {
                    kind: "location".into(),
                    latitude: Some(lat),
                    longitude: Some(lon),
                    ..Default::default()
                },
                None,
            ))
        }
        tl::enums::MessageMedia::Venue(venue) => {
            let coords = geo_coords(&venue.geo);
            Some((
                BackupMedia {
                    kind: "venue".into(),
                    venue_title: Some(venue.title.clone()),
                    venue_address: Some(venue.address.clone()),
                    venue_provider: Some(venue.provider.clone()),
                    latitude: coords.map(|c| c.0),
                    longitude: coords.map(|c| c.1),
                    ..Default::default()
                },
                None,
            ))
        }
        tl::enums::MessageMedia::Contact(contact) => Some((
            BackupMedia {
                kind: "contact".into(),
                contact_phone: Some(contact.phone_number.clone()),
                contact_first_name: Some(contact.first_name.clone()),
                contact_last_name: Some(contact.last_name.clone()),
                contact_user_id: (contact.user_id > 0).then(|| contact.user_id.to_string()),
                ..Default::default()
            },
            None,
        )),
        tl::enums::MessageMedia::Poll(wrapped) => {
            let tl::enums::Poll::Poll(poll) = &wrapped.poll;
            let mut votes: BTreeMap<Vec<u8>, (i32, bool, bool)> = BTreeMap::new();
            let tl::enums::PollResults::Results(results) = &wrapped.results;
            let total_voters = results.total_voters;
            if let Some(list) = &results.results {
                for entry in list {
                    let tl::enums::PollAnswerVoters::Voters(voter) = entry;
                    votes.insert(
                        voter.option.clone(),
                        (voter.voters.unwrap_or(0), voter.chosen, voter.correct),
                    );
                }
            }
            let mut options = Vec::new();
            for entry in &poll.answers {
                match entry {
                    tl::enums::PollAnswer::Answer(answer) => {
                        let vote = votes.get(&answer.option).copied();
                        options.push(BackupPollOption {
                            text: text_with_entities(&answer.text),
                            voters: vote.map(|v| v.0),
                            chosen: vote.is_some_and(|v| v.1),
                            correct: vote.is_some_and(|v| v.2),
                        });
                    }
                    _ => {}
                }
            }
            Some((
                BackupMedia {
                    kind: "poll".into(),
                    poll: Some(BackupPoll {
                        question: text_with_entities(&poll.question),
                        options,
                        quiz: poll.quiz,
                        closed: poll.closed,
                        multiple_choice: poll.multiple_choice,
                        total_voters,
                    }),
                    ..Default::default()
                },
                None,
            ))
        }
        tl::enums::MessageMedia::Dice(dice) => Some((
            BackupMedia {
                kind: "dice".into(),
                dice_emoticon: Some(dice.emoticon.clone()),
                dice_value: Some(dice.value),
                ..Default::default()
            },
            None,
        )),
        _ => None,
    }
}

fn describe_action(action: &tl::enums::MessageAction) -> (String, String) {
    use tl::enums::MessageAction as A;
    match action {
        A::ChatCreate(a) => ("chat_create".into(), format!("创建了群组「{}」", a.title)),
        A::ChatEditTitle(a) => ("chat_edit_title".into(), format!("把群组名称改为「{}」", a.title)),
        A::ChatEditPhoto(_) => ("chat_edit_photo".into(), "更新了群组头像".into()),
        A::ChatDeletePhoto => ("chat_delete_photo".into(), "删除了群组头像".into()),
        A::ChatAddUser(_) => ("chat_add_user".into(), "成员加入了群组".into()),
        A::ChatDeleteUser(_) => ("chat_delete_user".into(), "有成员离开了群组".into()),
        A::ChatJoinedByLink(_) => ("chat_joined_by_link".into(), "通过邀请链接加入了群组".into()),
        A::ChannelCreate(a) => ("channel_create".into(), format!("创建了频道「{}」", a.title)),
        A::ChatMigrateTo(_) => ("chat_migrate_to".into(), "群组已升级为超级群组".into()),
        A::ChannelMigrateFrom(a) => {
            ("channel_migrate_from".into(), format!("超级群组由群组「{}」升级而来", a.title))
        }
        A::PinMessage => ("pin_message".into(), "置顶了一条消息".into()),
        A::HistoryClear => ("history_clear".into(), "清空了聊天记录".into()),
        A::GameScore(a) => ("game_score".into(), format!("游戏得分 {}", a.score)),
        A::PhoneCall(a) => {
            let kind = if a.video { "视频通话" } else { "语音通话" };
            let text = match a.duration {
                Some(secs) if secs > 0 => format!("{kind} · {} 秒", secs),
                _ => kind.to_string(),
            };
            ("phone_call".into(), text)
        }
        A::ScreenshotTaken => ("screenshot_taken".into(), "截屏了".into()),
        A::CustomAction(a) => ("custom_action".into(), a.message.clone()),
        A::BotAllowed(_) => ("bot_allowed".into(), "允许了机器人访问".into()),
        A::ContactSignUp => ("contact_sign_up".into(), "加入了 Telegram".into()),
        A::SetMessagesTtl(a) => (
            "set_messages_ttl".into(),
            format!("消息自动删除时间改为 {} 秒", a.period),
        ),
        A::SetChatTheme(_) => ("set_chat_theme".into(), "更换了聊天主题".into()),
        A::ChatJoinedByRequest => ("chat_joined_by_request".into(), "通过申请加入了群组".into()),
        A::TopicCreate(a) => {
            let title = if a.title_missing { "未命名话题" } else { a.title.as_str() };
            ("topic_create".into(), format!("创建了话题「{title}」"))
        }
        A::TopicEdit(a) => match a.title.as_deref() {
            Some(title) => ("topic_edit".into(), format!("把话题改名为「{title}」")),
            None => ("topic_edit".into(), "编辑了话题".into()),
        },
        A::SetChatWallPaper(_) => ("set_chat_wallpaper".into(), "更换了聊天背景".into()),
        A::GiveawayLaunch(_) => ("giveaway_launch".into(), "发起了抽奖活动".into()),
        A::BoostApply(a) => ("boost_apply".into(), format!("为频道助力 {} 次", a.boosts)),
        A::Empty => ("empty".into(), "服务消息".into()),
        _ => ("service".into(), "服务消息".into()),
    }
}

fn collect_reply_ids(
    reply_to: &Option<tl::enums::MessageReplyHeader>,
) -> (Option<i32>, Option<i32>) {
    match reply_to {
        Some(tl::enums::MessageReplyHeader::Header(header)) => {
            (header.reply_to_msg_id, header.reply_to_top_id)
        }
        _ => (None, None),
    }
}

/// Extracts backup records from a raw `messages.getHistory` response.
pub(crate) fn extract_backup_page(
    raw: tl::enums::messages::Messages,
    fallback_peer: &PeerRefData,
    session: &TdlSession,
) -> BackupPage {
    let (raw_messages, chats, users) = match raw {
        tl::enums::messages::Messages::Messages(m) => (m.messages, m.chats, m.users),
        tl::enums::messages::Messages::Slice(m) => (m.messages, m.chats, m.users),
        tl::enums::messages::Messages::ChannelMessages(m) => (m.messages, m.chats, m.users),
        tl::enums::messages::Messages::NotModified(_) => {
            return BackupPage::default();
        }
    };

    let senders = collect_senders(&users, &chats);
    let raw_last_id = raw_messages
        .last()
        .map(|msg| match msg {
            tl::enums::Message::Message(m) => m.id,
            tl::enums::Message::Service(s) => s.id,
            tl::enums::Message::Empty(e) => e.id,
        })
        .unwrap_or(0);

    let protected_peers: std::collections::HashSet<_> = chats
        .iter()
        .filter_map(|chat| match chat {
            tl::enums::Chat::Chat(c) if c.noforwards => Some((PeerIdKind::Chat, c.id)),
            tl::enums::Chat::Channel(c) if c.noforwards => Some((PeerIdKind::Channel, c.id)),
            _ => None,
        })
        .collect();

    let mut messages = Vec::new();
    for message in raw_messages {
        match message {
            tl::enums::Message::Message(m) => {
                let key = tl_peer_key(&m.peer_id);
                let peer = resolve_tl_message_peer(
                    &m.peer_id,
                    fallback_peer,
                    &chats,
                    &users,
                    Some(session),
                );
                let origin = OriginRef::Message {
                    peer,
                    message_id: m.id,
                };
                let entities = m
                    .entities
                    .as_deref()
                    .map(from_tl_entities)
                    .unwrap_or_default();
                let (media, download) = match m.media.as_ref() {
                    Some(media) => match build_media(media, origin) {
                        Some((backup, download)) => (Some(backup), download),
                        None => (None, None),
                    },
                    None => (None, None),
                };
                let forwarded_from = m.fwd_from.as_ref().and_then(|fwd| match fwd {
                    tl::enums::MessageFwdHeader::Header(header) => Some(BackupForward {
                        from_id: header.from_id.as_ref().map(peer_key),
                        from_name: header.from_name.clone(),
                        date: Some(header.date),
                        channel_post: header.channel_post,
                        post_author: header.post_author.clone(),
                    }),
                });
                let (reply_to_message_id, reply_to_top_id) = collect_reply_ids(&m.reply_to);
                messages.push(BackupMessage {
                    id: m.id,
                    kind: "message".into(),
                    date: m.date,
                    from_id: m.from_id.as_ref().map(peer_key),
                    from_name: None,
                    post_author: m.post_author.clone(),
                    text: m.message.clone(),
                    entities,
                    reply_to_message_id,
                    reply_to_top_id,
                    grouped_id: m.grouped_id.map(|g| g.to_string()),
                    views: m.views,
                    forwards: m.forwards,
                    edit_date: m.edit_date,
                    silent: m.silent,
                    pinned: m.pinned,
                    noforwards: m.noforwards || protected_peers.contains(&key),
                    forwarded_from,
                    service_action: None,
                    service_text: None,
                    media,
                    download,
                });
            }
            tl::enums::Message::Service(s) => {
                let (service_action, service_text) = describe_action(&s.action);
                let (reply_to_message_id, reply_to_top_id) = collect_reply_ids(&s.reply_to);
                messages.push(BackupMessage {
                    id: s.id,
                    kind: "service".into(),
                    date: s.date,
                    from_id: s.from_id.as_ref().map(peer_key),
                    from_name: None,
                    post_author: None,
                    text: String::new(),
                    entities: Vec::new(),
                    reply_to_message_id,
                    reply_to_top_id,
                    grouped_id: None,
                    views: None,
                    forwards: None,
                    edit_date: None,
                    silent: s.silent,
                    pinned: false,
                    noforwards: false,
                    forwarded_from: None,
                    service_action: Some(service_action),
                    service_text: Some(service_text),
                    media: None,
                    download: None,
                });
            }
            tl::enums::Message::Empty(_) => {}
        }
    }

    BackupPage {
        messages,
        senders: senders.into_values().collect(),
        raw_last_id,
    }
}
