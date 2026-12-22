//! JSON + offline HTML rendering for [`super::run_chat_backup`].
//!
//! HTML pages are fully static (inline CSS/JS only, no external URLs required) and
//! reference downloaded media through relative paths.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Serialize;
use tdl_protocol::{
    BackupMedia, BackupMessage, BackupSender, MessageEntityData, MessageEntityKind,
};

use super::{MediaStatus, format_utc, format_utc_date, utc_parts};
use crate::error::EngineError;

const PAGE_SIZE: usize = 300;

pub(super) struct RenderContext<'a> {
    pub output_dir: &'a Path,
    pub chat_title: &'a str,
    pub chat_username: Option<&'a str>,
    pub chat_type: &'a str,
    pub chat_id: i64,
    pub start: Option<i32>,
    pub end: Option<i32>,
    pub export_html: bool,
    pub export_json: bool,
    pub senders: &'a std::collections::BTreeMap<String, BackupSender>,
    pub statuses: &'a std::collections::BTreeMap<i32, MediaStatus>,
    pub messages: &'a mut [BackupMessage],
    pub media_total: usize,
    pub media_done: usize,
    pub media_failed: usize,
    pub media_skipped: usize,
    pub exported_at: i64,
    pub app_version: &'a str,
}

#[derive(Debug, Serialize)]
struct ExportRange {
    start: Option<i32>,
    end: Option<i32>,
}

#[derive(Debug, Serialize)]
struct ExportChat<'a> {
    id: String,
    kind: &'a str,
    title: &'a str,
    username: Option<&'a str>,
}

#[derive(Debug, Serialize)]
struct ExportStats {
    messages: usize,
    media_total: usize,
    media_downloaded: usize,
    media_failed: usize,
    media_skipped: usize,
}

#[derive(Debug, Serialize)]
struct ExportDocument<'a> {
    schema: &'static str,
    version: u32,
    exported_at: i64,
    range: ExportRange,
    chat: ExportChat<'a>,
    stats: ExportStats,
    senders: Vec<&'a BackupSender>,
    messages: &'a [BackupMessage],
}

#[derive(Debug, Serialize)]
struct ManifestDocument<'a> {
    schema: &'static str,
    version: u32,
    generator: String,
    exported_at: i64,
    chat: ExportChat<'a>,
    range: ExportRange,
    stats: ExportStats,
    files: ManifestFiles,
}

#[derive(Debug, Serialize)]
struct ManifestFiles {
    json: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    html: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    style: Option<&'static str>,
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), EngineError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| EngineError::Io(format!("创建目录 {} 失败: {e}", parent.display())))?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("out");
    let tmp = path.with_file_name(format!(".{file_name}.tmp"));
    fs::write(&tmp, bytes)
        .map_err(|e| EngineError::Io(format!("写入 {} 失败: {e}", tmp.display())))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)
        .map_err(|e| EngineError::Io(format!("保存 {} 失败: {e}", path.display())))?;
    Ok(())
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn iso_utc(unix: i64) -> String {
    let (y, mo, d, h, mi, s) = utc_parts(unix);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

fn time_html(unix: i32) -> String {
    format!(
        "<time data-unix=\"{unix}\" datetime=\"{}\">{}</time>",
        iso_utc(unix as i64),
        escape_html(&format_utc(unix as i64))
    )
}

fn format_bytes(size: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = size as f64;
    if value >= GB {
        format!("{:.2} GB", value / GB)
    } else if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{size} B")
    }
}

fn format_duration_ms(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn sender_hue(key: &str) -> u16 {
    let mut hash: u32 = 2_166_136_261;
    for byte in key.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    (hash % 360) as u16
}

fn media_kind_label(kind: &str) -> &'static str {
    match kind {
        "photo" => "图片",
        "video" => "视频",
        "round_video" => "圆形视频",
        "gif" => "动图",
        "sticker" => "贴纸",
        "voice" => "语音",
        "audio" => "音频",
        "file" => "文件",
        "webpage" => "网页预览",
        "location" => "位置",
        "contact" => "联系人",
        "venue" => "地点",
        "poll" => "投票",
        "dice" => "骰子",
        _ => "媒体",
    }
}

fn snippet_for(msg: &BackupMessage) -> String {
    let text: String = msg
        .text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if !text.is_empty() {
        let mut snippet: String = text.chars().take(72).collect();
        if text.chars().count() > 72 {
            snippet.push('…');
        }
        return snippet;
    }
    if let Some(media) = &msg.media {
        let name = media
            .file_name
            .clone()
            .or_else(|| media.webpage_title.clone())
            .unwrap_or_default();
        if name.is_empty() {
            format!("[{}]", media_kind_label(&media.kind))
        } else {
            format!("[{}] {name}", media_kind_label(&media.kind))
        }
    } else {
        String::new()
    }
}

struct Span {
    start: usize,
    end: usize,
    open: String,
    close: String,
}

fn entity_tags(entity: &MessageEntityData) -> Option<(String, String)> {
    use MessageEntityKind as K;
    match &entity.kind {
        K::Bold => Some(("<strong>".into(), "</strong>".into())),
        K::Italic => Some(("<em>".into(), "</em>".into())),
        K::Underline => Some(("<u>".into(), "</u>".into())),
        K::Strike => Some(("<s>".into(), "</s>".into())),
        K::Code => Some(("<code>".into(), "</code>".into())),
        K::Pre { language } => {
            if language.trim().is_empty() {
                Some(("<pre><code>".into(), "</code></pre>".into()))
            } else {
                Some((
                    format!(
                        "<pre><code class=\"language-{}\">",
                        escape_html(language.trim())
                    ),
                    "</code></pre>".into(),
                ))
            }
        }
        K::TextUrl { url } => Some((
            format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">",
                escape_html(url)
            ),
            "</a>".into(),
        )),
        K::MentionName { .. } => Some((
            "<span class=\"mention\">".into(),
            "</span>".into(),
        )),
        K::Blockquote { .. } => Some(("<blockquote>".into(), "</blockquote>".into())),
        K::Spoiler => Some((
            "<span class=\"spoiler\" tabindex=\"0\">".into(),
            "</span>".into(),
        )),
    }
}

fn utf16_boundaries(text: &str) -> Vec<usize> {
    let total: usize = text.chars().map(char::len_utf16).sum();
    let mut map = vec![0usize; total + 1];
    let mut unit = 0usize;
    for (byte_index, ch) in text.char_indices() {
        let len = ch.len_utf16();
        for offset in 0..len {
            if unit + offset < map.len() {
                map[unit + offset] = byte_index;
            }
        }
        unit += len;
    }
    map[total] = text.len();
    map
}

fn render_rich_text(text: &str, entities: &[MessageEntityData]) -> String {
    if text.is_empty() {
        return String::new();
    }
    let boundaries = utf16_boundaries(text);
    let total_units = boundaries.len() - 1;
    let mut spans: Vec<Span> = entities
        .iter()
        .filter_map(|entity| {
            let (open, close) = entity_tags(entity)?;
            let start_u = entity.offset.max(0) as usize;
            let end_u = (entity.offset + entity.length).max(0) as usize;
            let start_u = start_u.min(total_units);
            let end_u = end_u.min(total_units);
            if start_u >= end_u {
                return None;
            }
            let start = boundaries[start_u];
            let end = boundaries[end_u];
            if start >= end {
                return None;
            }
            Some(Span {
                start,
                end,
                open,
                close,
            })
        })
        .collect();
    if spans.is_empty() {
        return escape_html(text);
    }
    spans.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));
    let mut points: Vec<usize> = vec![0, text.len()];
    for span in &spans {
        points.push(span.start);
        points.push(span.end);
    }
    points.sort_unstable();
    points.dedup();

    let mut out = String::new();
    let mut active: Vec<usize> = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a >= b {
            continue;
        }
        let wanted: Vec<usize> = spans
            .iter()
            .enumerate()
            .filter(|(_, span)| span.start <= a && span.end >= b)
            .map(|(index, _)| index)
            .collect();
        let mut common = 0usize;
        while common < active.len()
            && common < wanted.len()
            && active[common] == wanted[common]
        {
            common += 1;
        }
        while active.len() > common {
            let index = active.pop().unwrap_or(0);
            out.push_str(&spans[index].close);
        }
        for index in &wanted[common..] {
            out.push_str(&spans[*index].open);
        }
        active = wanted;
        out.push_str(&escape_html(&text[a..b]));
    }
    while let Some(index) = active.pop() {
        out.push_str(&spans[index].close);
    }
    out
}

fn resolve_sender(
    msg: &BackupMessage,
    senders: &std::collections::BTreeMap<String, BackupSender>,
    chat_title: &str,
) -> (String, Option<String>) {
    if let Some(key) = msg.from_id.as_deref() {
        if let Some(sender) = senders.get(key) {
            return (sender.name.clone(), sender.username.clone());
        }
        if let Some(id) = key.strip_prefix("user:") {
            return (format!("用户 {id}"), None);
        }
        if let Some(id) = key.strip_prefix("chat:") {
            return (format!("群组 {id}"), None);
        }
        if let Some(id) = key.strip_prefix("channel:") {
            return (format!("频道 {id}"), None);
        }
        return (key.to_string(), None);
    }
    if let Some(author) = msg.post_author.as_deref().filter(|s| !s.trim().is_empty()) {
        return (author.trim().to_string(), None);
    }
    (chat_title.to_string(), None)
}

fn render_reply(
    msg: &BackupMessage,
    replies: &HashMap<i32, ReplyInfo>,
) -> String {
    let Some(reply_id) = msg.reply_to_message_id else {
        return String::new();
    };
    match replies.get(&reply_id) {
        Some(info) => {
            let snippet = if info.snippet.is_empty() {
                "（无文字内容）".to_string()
            } else {
                escape_html(&info.snippet)
            };
            format!(
                "<a class=\"reply\" href=\"page_{:04}.html#msg-{reply_id}\"><span class=\"reply-bar\"></span><span class=\"reply-body\"><span class=\"reply-who\">回复 {} · #{reply_id}</span><span class=\"reply-text\">{snippet}</span></span></a>",
                info.page,
                escape_html(&info.sender)
            )
        }
        None => format!(
            "<div class=\"reply reply-missing\"><span class=\"reply-bar\"></span><span class=\"reply-body\"><span class=\"reply-who\">回复消息 #{reply_id}（不在本次导出范围内）</span></span></div>"
        ),
    }
}

fn render_forwarded(
    msg: &BackupMessage,
    senders: &std::collections::BTreeMap<String, BackupSender>,
) -> String {
    let Some(fwd) = &msg.forwarded_from else {
        return String::new();
    };
    let from = fwd
        .from_id
        .as_deref()
        .and_then(|key| senders.get(key))
        .map(|sender| sender.name.clone())
        .or_else(|| fwd.from_name.clone())
        .unwrap_or_else(|| "未知来源".to_string());
    let mut extra = String::new();
    if let Some(author) = fwd.post_author.as_deref().filter(|a| !a.trim().is_empty()) {
        extra.push_str(&format!(" · {}", escape_html(author)));
    }
    if let Some(post) = fwd.channel_post {
        extra.push_str(&format!(" · 帖子 #{post}"));
    }
    format!(
        "<div class=\"forwarded\">↪ 转发自 <strong>{}</strong>{extra}</div>",
        escape_html(&from)
    )
}

fn render_media(
    msg: &BackupMessage,
    media: &BackupMedia,
    statuses: &std::collections::BTreeMap<i32, MediaStatus>,
) -> String {
    let kind = media.kind.as_str();
    match kind {
        "webpage" => {
            let url = media.webpage_url.clone().unwrap_or_default();
            let title = media
                .webpage_title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| url.clone());
            let site = media.webpage_site_name.clone().unwrap_or_default();
            let description = media.webpage_description.clone().unwrap_or_default();
            if url.is_empty() && title.is_empty() {
                return String::new();
            }
            let mut out = String::from("<a class=\"web-card\"");
            if url.starts_with("http://") || url.starts_with("https://") {
                out.push_str(&format!(
                    " href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\"",
                    escape_html(&url)
                ));
            }
            out.push('>');
            if !site.is_empty() {
                out.push_str(&format!(
                    "<span class=\"web-site\">{}</span>",
                    escape_html(&site)
                ));
            }
            out.push_str(&format!(
                "<span class=\"web-title\">{}</span>",
                escape_html(&title)
            ));
            if !description.is_empty() {
                out.push_str(&format!(
                    "<span class=\"web-desc\">{}</span>",
                    escape_html(&description)
                ));
            }
            if !url.is_empty() {
                out.push_str(&format!(
                    "<span class=\"web-url\">{}</span>",
                    escape_html(&url)
                ));
            }
            out.push_str("</a>");
            return out;
        }
        "location" => {
            let lat = media.latitude.unwrap_or(0.0);
            let lon = media.longitude.unwrap_or(0.0);
            return format!(
                "<div class=\"meta-card\"><span class=\"meta-icon\">📍</span><div><div class=\"meta-title\">位置</div><div class=\"meta-sub\">{lat:.5}, {lon:.5}</div></div><a class=\"meta-link\" href=\"https://www.openstreetmap.org/?mlat={lat}&amp;mlon={lon}#map=15/{lat}/{lon}\" target=\"_blank\" rel=\"noopener noreferrer\">地图</a></div>"
            );
        }
        "venue" => {
            let title = media.venue_title.clone().unwrap_or_else(|| "地点".to_string());
            let address = media.venue_address.clone().unwrap_or_default();
            let coords = match (media.latitude, media.longitude) {
                (Some(lat), Some(lon)) => format!("{lat:.5}, {lon:.5}"),
                _ => String::new(),
            };
            return format!(
                "<div class=\"meta-card\"><span class=\"meta-icon\">📍</span><div><div class=\"meta-title\">{}</div><div class=\"meta-sub\">{}</div></div>{}</div>",
                escape_html(&title),
                escape_html(&address),
                if coords.is_empty() { String::new() } else { format!("<span class=\"meta-sub\">{coords}</span>") }
            );
        }
        "contact" => {
            let name = [media.contact_first_name.as_deref(), media.contact_last_name.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ");
            let phone = media.contact_phone.clone().unwrap_or_default();
            return format!(
                "<div class=\"meta-card\"><span class=\"meta-icon\">👤</span><div><div class=\"meta-title\">{}</div><div class=\"meta-sub\">{}</div></div></div>",
                escape_html(if name.trim().is_empty() { "联系人" } else { name.trim() }),
                escape_html(&phone)
            );
        }
        "poll" => {
            let Some(poll) = &media.poll else {
                return String::new();
            };
            let mut out = format!(
                "<div class=\"poll\"><div class=\"poll-q\">{}</div><ul class=\"poll-options\">",
                escape_html(&poll.question)
            );
            for option in &poll.options {
                let mut classes = String::from("poll-option");
                if option.chosen {
                    classes.push_str(" chosen");
                }
                if option.correct {
                    classes.push_str(" correct");
                }
                let votes = option
                    .voters
                    .map(|v| format!(" · {v} 票"))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "<li class=\"{classes}\"><span>{}</span><span class=\"poll-votes\">{}{votes}</span></li>",
                    escape_html(&option.text),
                    if option.correct { "✓ " } else if option.chosen { "● " } else { "" }
                ));
            }
            out.push_str("</ul>");
            let mut tags: Vec<String> = Vec::new();
            if poll.quiz {
                tags.push("测验".into());
            }
            if poll.multiple_choice {
                tags.push("多选".into());
            }
            if poll.closed {
                tags.push("已结束".into());
            }
            if let Some(total) = poll.total_voters {
                tags.push(if total == 1 { "1 人参与".to_string() } else { format!("{total} 人参与") });
            }
            if !tags.is_empty() {
                out.push_str(&format!(
                    "<div class=\"poll-meta\">{}</div>",
                    escape_html(&tags.join(" · "))
                ));
            }
            out.push_str("</div>");
            return out;
        }
        "dice" => {
            return format!(
                "<div class=\"meta-card\"><span class=\"meta-icon\">{}</span><div><div class=\"meta-title\">骰子 · {}</div><div class=\"meta-sub\">点数 {}</div></div></div>",
                escape_html(media.dice_emoticon.as_deref().unwrap_or("🎲")),
                escape_html(media.dice_emoticon.as_deref().unwrap_or("🎲")),
                media.dice_value.unwrap_or(0)
            );
        }
        _ => {}
    }

    let label = media_kind_label(kind);
    let status = statuses.get(&msg.id);
    let file = media.file.as_deref();
    if let Some(path) = file {
        let href = escape_html(path);
        let name = escape_html(media.file_name.as_deref().unwrap_or(label));
        let size = media.size.map(format_bytes).unwrap_or_default();
        let duration = media.duration_ms.map(format_duration_ms);
        match kind {
            "photo" | "sticker" => {
                let cls = if kind == "sticker" {
                    "media-img sticker"
                } else {
                    "media-img"
                };
                return format!(
                    "<a class=\"media-link\" href=\"{href}\" target=\"_blank\" rel=\"noopener\"><img class=\"{cls}\" src=\"{href}\" loading=\"lazy\" alt=\"{name}\"></a>"
                );
            }
            "video" | "round_video" | "gif" => {
                return format!(
                    "<div class=\"media-block\"><video class=\"media-video\" controls preload=\"metadata\" src=\"{href}\"></video><div class=\"media-foot\"><span>{label}{}</span><span>{name} · {size}</span></div></div>",
                    duration.map(|d| format!(" · {d}")).unwrap_or_default()
                );
            }
            "voice" | "audio" => {
                return format!(
                    "<div class=\"media-block\"><div class=\"audio-head\"><span>{label}</span><span>{name}{}</span></div><audio class=\"media-audio\" controls preload=\"metadata\" src=\"{href}\"></audio></div>",
                    duration.map(|d| format!(" · {d}")).unwrap_or_default()
                );
            }
            _ => {
                return format!(
                    "<a class=\"file-card\" href=\"{href}\" download><span class=\"file-icon\">📎</span><span class=\"file-info\"><span class=\"file-name\">{name}</span><span class=\"file-sub\">{label} · {size}</span></span></a>"
                );
            }
        }
    }

    // Not downloaded (or no permission / skipped / failed): show metadata + reason.
    let reason = match status {
        Some(st) if st.status == "failed" => format!(
            "下载失败：{}",
            st.error.as_deref().unwrap_or("未知错误")
        ),
        Some(st) if st.status == "skipped" => format!(
            "已跳过：{}",
            st.error.as_deref().unwrap_or("超过大小上限")
        ),
        _ => "媒体未下载（仅保留元数据）".to_string(),
    };
    let name = media.file_name.as_deref().unwrap_or("未命名文件");
    let size = media
        .size
        .map(|s| format!(" · {}", format_bytes(s)))
        .unwrap_or_default();
    let duration = media
        .duration_ms
        .map(|ms| format!(" · {}", format_duration_ms(ms)))
        .unwrap_or_default();
    format!(
        "<div class=\"media-missing\"><span class=\"media-missing-icon\">▢</span><div><div class=\"media-missing-name\">{label} · {}</div><div class=\"media-missing-sub\">{}{size}{duration} · {}</div></div></div>",
        escape_html(name),
        escape_html(name),
        escape_html(&reason)
    )
}

struct ReplyInfo {
    page: usize,
    sender: String,
    snippet: String,
}

fn html_shell(
    title: &str,
    header_html: &str,
    nav_html: &str,
    content_html: &str,
    footer_html: &str,
) -> String {
    format!(
        "<!doctype html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"generator\" content=\"TDL Next\">\n<title>{}</title>\n<link rel=\"stylesheet\" href=\"assets/style.css\">\n</head>\n<body>\n<div class=\"page-shell\">\n{header_html}\n{nav_html}\n<main class=\"wrap\">\n{content_html}\n</main>\n{footer_html}\n</div>\n<script>\n(function(){{document.querySelectorAll('time[data-unix]').forEach(function(el){{var ts=parseInt(el.dataset.unix,10);if(!isNaN(ts)){{var d=new Date(ts*1000);el.textContent=d.toLocaleString('zh-CN',{{year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false}});el.title=d.toString();}}}});document.querySelectorAll('.spoiler').forEach(function(el){{el.addEventListener('click',function(){{el.classList.toggle('revealed');}});}});}})();\n</script>\n</body>\n</html>\n",
        escape_html(title)
    )
}

const STYLE_CSS: &str = r#":root {
  --bg: #0b0f15;
  --bg-soft: #10161f;
  --surface: #131a24;
  --surface-2: #1a2331;
  --border: #243042;
  --border-strong: #33455e;
  --text: #e8eef7;
  --muted: #8fa1b9;
  --muted-2: #6b7d95;
  --blue: #4cb5ff;
  --blue-strong: #2aabee;
  --orange: #ff8a4c;
  --accent: #7cc4ff;
  --link: #73c7ff;
  --danger: #ff7a7a;
  --ok: #64d99a;
  --code-bg: #0d131c;
  --shadow: 0 10px 30px rgba(0, 0, 0, 0.35);
  --radius: 16px;
}
@media (prefers-color-scheme: light) {
  :root {
    --bg: #f4f6fb;
    --bg-soft: #eef2f8;
    --surface: #ffffff;
    --surface-2: #f4f6fb;
    --border: #dde4ef;
    --border-strong: #c5d1e2;
    --text: #172132;
    --muted: #5e6f86;
    --muted-2: #8494aa;
    --blue: #1284d6;
    --blue-strong: #0f74c4;
    --orange: #e0662b;
    --accent: #0f74c4;
    --link: #0b6fc2;
    --danger: #c43b3b;
    --ok: #1b8a55;
    --code-bg: #eef2f8;
    --shadow: 0 8px 24px rgba(32, 54, 86, 0.08);
  }
}
* { box-sizing: border-box; }
html { color-scheme: dark light; }
body {
  margin: 0;
  background:
    radial-gradient(900px 460px at 8% -8%, rgba(42, 171, 238, 0.16), transparent 62%),
    radial-gradient(820px 460px at 100% 0%, rgba(255, 138, 76, 0.12), transparent 58%),
    var(--bg);
  color: var(--text);
  font: 14.5px/1.65 "Segoe UI", "PingFang SC", "Microsoft YaHei", system-ui, -apple-system, sans-serif;
  -webkit-font-smoothing: antialiased;
}
a { color: var(--link); text-decoration: none; }
a:hover { text-decoration: underline; }
.page-shell { max-width: 920px; margin: 0 auto; padding: 26px 18px 56px; }
.hero {
  position: relative;
  overflow: hidden;
  padding: 24px 26px 22px;
  border: 1px solid var(--border);
  border-radius: 20px;
  background: linear-gradient(180deg, var(--surface), var(--bg-soft));
  box-shadow: var(--shadow);
}
.hero::before {
  content: "";
  position: absolute;
  inset: 0 0 auto 0;
  height: 3px;
  background: linear-gradient(90deg, var(--blue-strong), var(--orange));
}
.hero-row { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
.chat-avatar {
  width: 58px;
  height: 58px;
  flex-shrink: 0;
  display: grid;
  place-items: center;
  border-radius: 18px;
  color: #fff;
  font-size: 24px;
  font-weight: 700;
  background: linear-gradient(135deg, var(--blue-strong), var(--orange));
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.16), 0 10px 24px rgba(42, 171, 238, 0.22);
}
.hero-title { min-width: 0; }
.hero h1 { margin: 0; font-size: 22px; line-height: 1.3; letter-spacing: 0.01em; word-break: break-word; }
.hero-sub { margin-top: 4px; color: var(--muted); font-size: 13px; }
.hero-badges { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 16px; }
.chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 11px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--surface-2);
  color: var(--muted);
  font-size: 12.5px;
  white-space: nowrap;
}
.chip strong { color: var(--text); font-weight: 600; }
.chip.blue { border-color: rgba(42, 171, 238, 0.35); }
.chip.orange { border-color: rgba(255, 138, 76, 0.38); }
.topbar {
  position: sticky;
  top: 10px;
  z-index: 20;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin: 14px 0 6px;
  padding: 10px 14px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: color-mix(in srgb, var(--bg-soft) 88%, transparent);
  backdrop-filter: blur(10px);
  box-shadow: 0 6px 20px rgba(0, 0, 0, 0.18);
}
.topbar .brand { font-size: 13px; font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.topbar nav { display: flex; align-items: center; gap: 6px; flex-shrink: 0; }
.topbar nav a, .topbar nav span {
  padding: 5px 10px;
  border-radius: 9px;
  border: 1px solid transparent;
  font-size: 12.5px;
  color: var(--muted);
}
.topbar nav a:hover { background: var(--surface-2); color: var(--text); text-decoration: none; border-color: var(--border); }
.topbar nav span.disabled { opacity: 0.4; }
.wrap { padding-top: 6px; }
.day-sep {
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 26px 2px 12px;
  color: var(--muted);
  font-size: 12.5px;
  font-weight: 600;
  letter-spacing: 0.04em;
}
.day-sep::before, .day-sep::after { content: ""; height: 1px; flex: 1; background: var(--border); }
.msg {
  margin: 10px 0;
  padding: 13px 15px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface);
  transition: border-color 0.15s ease, transform 0.15s ease;
}
.msg:hover { border-color: var(--border-strong); }
.msg:target { border-color: var(--blue-strong); box-shadow: 0 0 0 2px rgba(42, 171, 238, 0.22); }
.msg-head { display: flex; align-items: flex-start; gap: 10px; }
.avatar {
  width: 34px;
  height: 34px;
  flex-shrink: 0;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: #fff;
  font-size: 13.5px;
  font-weight: 700;
  background: hsl(var(--avatar-h, 205) 58% 46%);
}
.who { min-width: 0; display: flex; flex-wrap: wrap; align-items: baseline; column-gap: 8px; row-gap: 1px; }
.sender { font-weight: 650; color: hsl(var(--sender-h, 205) 78% 70%); font-size: 14px; }
@media (prefers-color-scheme: light) { .sender { color: hsl(var(--sender-h, 205) 62% 38%); } }
.handle { color: var(--muted-2); font-size: 12.5px; }
.time { color: var(--muted-2); font-size: 11.5px; margin-left: auto; white-space: nowrap; }
.msg-body { margin: 8px 0 0 44px; }
.text { white-space: pre-wrap; overflow-wrap: anywhere; font-size: 14.5px; line-height: 1.7; }
.text a { color: var(--link); text-decoration: underline; text-underline-offset: 2px; }
.text code { padding: 1px 5px; border-radius: 5px; background: var(--code-bg); border: 1px solid var(--border); font: 12.5px/1.5 "Cascadia Code", Consolas, monospace; }
.text pre { margin: 8px 0; padding: 10px 12px; overflow: auto; border-radius: 10px; background: var(--code-bg); border: 1px solid var(--border); }
.text pre code { padding: 0; border: 0; background: transparent; white-space: pre; }
.text blockquote { margin: 8px 0; padding: 4px 12px; border-left: 3px solid var(--blue-strong); background: var(--surface-2); border-radius: 0 8px 8px 0; color: var(--muted); }
.mention { color: var(--link); }
.spoiler { border-radius: 4px; background: var(--text); color: transparent; cursor: pointer; padding: 0 2px; transition: 0.15s ease; }
.spoiler.revealed, .spoiler:hover, .spoiler:focus { background: transparent; color: inherit; }
.forwarded { margin: 0 0 8px 44px; color: var(--muted); font-size: 12.5px; }
.forwarded strong { color: var(--text); font-weight: 600; }
.reply {
  display: flex;
  gap: 9px;
  margin: 0 0 9px 44px;
  padding: 7px 10px;
  border-radius: 10px;
  background: var(--surface-2);
  color: inherit;
  text-decoration: none;
}
.reply:hover { text-decoration: none; background: color-mix(in srgb, var(--surface-2) 72%, var(--blue-strong)); }
.reply-bar { width: 3px; flex-shrink: 0; border-radius: 2px; background: linear-gradient(180deg, var(--blue-strong), var(--orange)); }
.reply-body { min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.reply-who { color: var(--blue); font-size: 12px; font-weight: 600; }
.reply-text { color: var(--muted); font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 62ch; }
.reply-missing .reply-who { color: var(--muted); font-weight: 500; }
.media-block, .media-link, .file-card, .media-missing, .web-card, .meta-card, .poll {
  margin: 10px 0 0 44px;
}
.media-link { display: block; }
.media-img {
  display: block;
  max-width: 100%;
  max-height: 540px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--surface-2);
  object-fit: contain;
}
.media-img.sticker { max-width: 220px; max-height: 220px; background: transparent; border: 0; }
.media-video { display: block; width: 100%; max-height: 560px; border-radius: 12px; border: 1px solid var(--border); background: #000; }
.media-foot { display: flex; justify-content: space-between; gap: 10px; margin-top: 6px; color: var(--muted); font-size: 12px; overflow-wrap: anywhere; }
.audio-head { display: flex; justify-content: space-between; gap: 10px; color: var(--muted); font-size: 12px; margin-bottom: 6px; overflow-wrap: anywhere; }
.media-audio { width: 100%; }
.file-card {
  display: inline-flex;
  align-items: center;
  gap: 11px;
  min-width: min(100%, 340px);
  padding: 11px 13px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-2);
  color: var(--text);
}
.file-card:hover { text-decoration: none; border-color: var(--blue-strong); }
.file-icon { font-size: 20px; }
.file-info { display: flex; flex-direction: column; min-width: 0; }
.file-name { font-weight: 600; font-size: 13.5px; overflow-wrap: anywhere; }
.file-sub { color: var(--muted); font-size: 12px; }
.media-missing {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 11px 13px;
  border: 1px dashed var(--border-strong);
  border-radius: 12px;
  background: var(--surface-2);
  color: var(--muted);
  font-size: 12.5px;
}
.media-missing-icon { font-size: 18px; color: var(--muted-2); }
.media-missing-name { color: var(--text); font-weight: 600; overflow-wrap: anywhere; }
.media-missing-sub { overflow-wrap: anywhere; }
.web-card {
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-width: 560px;
  padding: 11px 13px;
  border: 1px solid var(--border);
  border-left: 3px solid var(--blue-strong);
  border-radius: 8px 12px 12px 8px;
  background: var(--surface-2);
  color: var(--text);
}
.web-card:hover { text-decoration: none; border-color: var(--border-strong); }
.web-site { color: var(--muted); font-size: 11.5px; text-transform: uppercase; letter-spacing: 0.04em; }
.web-title { font-weight: 600; font-size: 13.5px; }
.web-desc { color: var(--muted); font-size: 12.5px; white-space: pre-wrap; }
.web-url { color: var(--blue); font-size: 12px; overflow-wrap: anywhere; }
.meta-card {
  display: flex;
  align-items: center;
  gap: 11px;
  max-width: 560px;
  padding: 11px 13px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-2);
}
.meta-icon { font-size: 20px; }
.meta-title { font-weight: 600; font-size: 13.5px; }
.meta-sub { color: var(--muted); font-size: 12.5px; overflow-wrap: anywhere; }
.meta-link { margin-left: auto; font-size: 12.5px; white-space: nowrap; }
.poll {
  max-width: 560px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-2);
}
.poll-q { font-weight: 650; font-size: 14px; margin-bottom: 8px; }
.poll-options { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
.poll-option { display: flex; justify-content: space-between; gap: 10px; padding: 7px 10px; border-radius: 9px; border: 1px solid var(--border); background: var(--surface); font-size: 13px; }
.poll-option.chosen { border-color: var(--blue-strong); }
.poll-option.correct { border-color: var(--ok); color: var(--ok); }
.poll-votes { color: var(--muted); font-size: 12px; white-space: nowrap; }
.poll-meta { margin-top: 8px; color: var(--muted-2); font-size: 12px; }
.msg-meta { display: flex; flex-wrap: wrap; gap: 10px; margin: 9px 0 0 44px; color: var(--muted-2); font-size: 11.5px; }
.service {
  display: flex;
  align-items: center;
  gap: 10px;
  margin: 12px 4px;
  color: var(--muted);
  font-size: 12px;
}
.service-line { flex: 1; height: 1px; background: var(--border); }
.service-body { padding: 4px 12px; border-radius: 999px; border: 1px solid var(--border); background: var(--surface-2); text-align: center; max-width: 80%; }
.service-body .time { margin-left: 6px; }
.empty-card { margin: 18px 0; padding: 26px; text-align: center; color: var(--muted); border: 1px dashed var(--border-strong); border-radius: var(--radius); background: var(--surface); }
.page-index h2 { margin: 26px 2px 10px; font-size: 15px; font-weight: 650; }
.page-list { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
.page-card {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface);
  color: var(--text);
  transition: border-color 0.15s ease, transform 0.15s ease;
}
.page-card:hover { text-decoration: none; border-color: var(--blue-strong); transform: translateY(-1px); }
.page-card strong { font-size: 13.5px; }
.page-card span { color: var(--muted); font-size: 12px; }
.download-row { display: flex; flex-wrap: wrap; gap: 9px; margin-top: 14px; }
.btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 13px;
  border-radius: 10px;
  border: 1px solid var(--border);
  background: var(--surface-2);
  color: var(--text);
  font-size: 12.5px;
  font-weight: 600;
}
.btn:hover { text-decoration: none; border-color: var(--blue-strong); }
.btn.primary { border-color: transparent; background: linear-gradient(135deg, var(--blue-strong), var(--orange)); color: #fff; }
.footer { margin-top: 34px; padding-top: 14px; border-top: 1px solid var(--border); color: var(--muted-2); font-size: 12px; display: flex; flex-wrap: wrap; gap: 6px 14px; justify-content: space-between; }
@media (max-width: 680px) {
  .page-shell { padding: 14px 10px 40px; }
  .hero { padding: 18px 16px; }
  .msg-body, .forwarded, .reply, .media-block, .media-link, .file-card, .media-missing, .web-card, .meta-card, .poll, .msg-meta { margin-left: 0; }
  .msg-head .time { margin-left: 0; }
  .page-list { grid-template-columns: 1fr; }
  .reply-text { max-width: 40ch; }
}
"#;

fn chat_title_with_handle(ctx: &RenderContext<'_>) -> String {
    match ctx.chat_username.as_deref().filter(|u| !u.is_empty()) {
        Some(username) => format!("@{}", username.trim_start_matches('@')),
        None => String::new(),
    }
}

fn range_html(start: Option<i32>, end: Option<i32>) -> String {
    match (start, end) {
        (None, None) => "全部时间".to_string(),
        (Some(s), None) => format!("{} 起", time_html(s)),
        (None, Some(e)) => format!("截至 {}", time_html(e)),
        (Some(s), Some(e)) => format!("{} → {}", time_html(s), time_html(e)),
    }
}

fn badges_html(ctx: &RenderContext<'_>, message_count: usize) -> String {
    let mut out = String::from("<div class=\"hero-badges\">");
    out.push_str(&format!(
        "<span class=\"chip blue\"><strong>{message_count}</strong> 条消息</span>"
    ));
    out.push_str(&format!(
        "<span class=\"chip orange\"><strong>{}</strong> / {} 个媒体已下载</span>",
        ctx.media_done, ctx.media_total
    ));
    if ctx.media_failed > 0 {
        out.push_str(&format!(
            "<span class=\"chip\"><strong>{}</strong> 个媒体失败</span>",
            ctx.media_failed
        ));
    }
    if ctx.media_skipped > 0 {
        out.push_str(&format!(
            "<span class=\"chip\"><strong>{}</strong> 个媒体超过大小上限已跳过</span>",
            ctx.media_skipped
        ));
    }
    out.push_str(&format!(
        "<span class=\"chip\">时间范围 <strong>{}</strong></span>",
        range_html(ctx.start, ctx.end)
    ));
    out.push_str("</div>");
    out
}

pub(super) fn render_outputs(ctx: &mut RenderContext<'_>) -> Result<(), EngineError> {
    // 1) Enrich messages in place: resolved sender names + downloaded relative paths.
    for message in ctx.messages.iter_mut() {
        let (name, _username) = resolve_sender(message, ctx.senders, ctx.chat_title);
        message.from_name = Some(name);
        if let Some(media) = message.media.as_mut()
            && let Some(status) = ctx.statuses.get(&message.id)
            && status.status == "done"
        {
            media.file = status.path.clone();
        }
    }

    // 2) JSON backup + manifest.
    if ctx.export_json {
        let document = ExportDocument {
            schema: "tdl-next.chat-backup",
            version: 1,
            exported_at: ctx.exported_at,
            range: ExportRange {
                start: ctx.start,
                end: ctx.end,
            },
            chat: ExportChat {
                id: ctx.chat_id.to_string(),
                kind: ctx.chat_type,
                title: ctx.chat_title,
                username: ctx.chat_username,
            },
            stats: ExportStats {
                messages: ctx.messages.len(),
                media_total: ctx.media_total,
                media_downloaded: ctx.media_done,
                media_failed: ctx.media_failed,
                media_skipped: ctx.media_skipped,
            },
            senders: ctx.senders.values().collect(),
            messages: ctx.messages,
        };
        let data_dir = ctx.output_dir.join("data");
        fs::create_dir_all(&data_dir)
            .map_err(|e| EngineError::Io(format!("创建 data 目录失败: {e}")))?;
        let bytes = serde_json::to_vec(&document)
            .map_err(|e| EngineError::Io(format!("序列化备份 JSON 失败: {e}")))?;
        write_atomic(&data_dir.join("export.json"), &bytes)?;

        let manifest = ManifestDocument {
            schema: "tdl-next.chat-backup-manifest",
            version: 1,
            generator: format!("TDL Next {}", ctx.app_version),
            exported_at: ctx.exported_at,
            chat: ExportChat {
                id: ctx.chat_id.to_string(),
                kind: ctx.chat_type,
                title: ctx.chat_title,
                username: ctx.chat_username,
            },
            range: ExportRange {
                start: ctx.start,
                end: ctx.end,
            },
            stats: ExportStats {
                messages: ctx.messages.len(),
                media_total: ctx.media_total,
                media_downloaded: ctx.media_done,
                media_failed: ctx.media_failed,
                media_skipped: ctx.media_skipped,
            },
            files: ManifestFiles {
                json: "export.json",
                html: ctx.export_html.then_some("../index.html"),
                style: ctx.export_html.then_some("../assets/style.css"),
            },
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| EngineError::Io(format!("序列化 manifest 失败: {e}")))?;
        write_atomic(&data_dir.join("manifest.json"), &manifest_bytes)?;
    }

    // 3) Offline HTML.
    if !ctx.export_html {
        return Ok(());
    }
    let assets_dir = ctx.output_dir.join("assets");
    fs::create_dir_all(&assets_dir)
        .map_err(|e| EngineError::Io(format!("创建 assets 目录失败: {e}")))?;
    write_atomic(&assets_dir.join("style.css"), STYLE_CSS.as_bytes())?;

    let chat_handle = chat_title_with_handle(ctx);
    let initial = ctx
        .chat_title
        .chars()
        .find(|c| !c.is_whitespace())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "T".to_string());

    let page_count = ctx.messages.len().div_ceil(PAGE_SIZE).max(1);

    // Reply lookup map: id -> (page, sender, snippet)
    let mut replies: HashMap<i32, ReplyInfo> = HashMap::new();
    for (index, message) in ctx.messages.iter().enumerate() {
        replies.insert(
            message.id,
            ReplyInfo {
                page: index / PAGE_SIZE + 1,
                sender: message
                    .from_name
                    .clone()
                    .unwrap_or_else(|| ctx.chat_title.to_string()),
                snippet: snippet_for(message),
            },
        );
    }

    // ---- index.html ----
    let mut index_content = String::new();
    index_content.push_str(&format!(
        "<section class=\"page-index\"><h2>备份内容</h2><div class=\"page-list\">"
    ));
    for page_index in 0..page_count {
        let chunk_start = page_index * PAGE_SIZE;
        let chunk_end = ((page_index + 1) * PAGE_SIZE).min(ctx.messages.len());
        let chunk = &ctx.messages[chunk_start..chunk_end];
        let label = format!("第 {} 页", page_index + 1);
        let sub = if chunk.is_empty() {
            "没有符合范围的消息".to_string()
        } else {
            let first = format_utc_date(chunk[0].date as i64);
            let last = format_utc_date(chunk[chunk.len() - 1].date as i64);
            let range = if first == last {
                first
            } else {
                format!("{first} → {last}")
            };
            format!("{range} · {} 条", chunk.len())
        };
        index_content.push_str(&format!(
            "<a class=\"page-card\" href=\"page_{:04}.html\"><strong>{label}</strong><span>{}</span></a>",
            page_index + 1,
            escape_html(&sub)
        ));
    }
    index_content.push_str("</div>");
    index_content.push_str("<div class=\"download-row\">");
    index_content.push_str(&format!(
        "<a class=\"btn primary\" href=\"page_{:04}.html\">开始阅读</a>",
        page_count
    ));
    if ctx.export_json {
        index_content.push_str("<a class=\"btn\" href=\"data/export.json\" download>下载结构化 JSON</a>");
    }
    index_content.push_str("</div>");
    index_content.push_str(
        "<p style=\"margin-top:16px;color:var(--muted);font-size:12.5px\">所有页面均为离线静态 HTML，图片/视频/音频直接读取本地 media 目录；日期分隔按 UTC 日期分组，时间会按你的本地时区显示。</p></section>",
    );

    let hero_sub = if chat_handle.is_empty() {
        format!(
            "{} · {}",
            escape_html(ctx.chat_type),
            range_html(ctx.start, ctx.end)
        )
    } else {
        format!(
            "{} · {} · {}",
            escape_html(ctx.chat_title),
            escape_html(&chat_handle),
            range_html(ctx.start, ctx.end)
        )
    };
    let hero_html = format!(
        "<header class=\"hero\"><div class=\"hero-row\"><div class=\"chat-avatar\">{}</div><div class=\"hero-title\"><h1>{}</h1><div class=\"hero-sub\">{}</div></div></div>{}</header>",
        escape_html(&initial),
        escape_html(ctx.chat_title),
        hero_sub,
        badges_html(ctx, ctx.messages.len())
    );
    let footer_html = format!(
        "<footer class=\"footer\"><span>由 TDL Next {} 生成 · <time data-unix=\"{}\">{}</time></span><span>离线备份 · 单会话导出</span></footer>",
        escape_html(ctx.app_version),
        ctx.exported_at,
        escape_html(&format_utc(ctx.exported_at))
    );
    let index_html = html_shell(
        &format!("{} · 备份导出", ctx.chat_title),
        &hero_html,
        "",
        &index_content,
        &footer_html,
    );
    write_atomic(&ctx.output_dir.join("index.html"), index_html.as_bytes())?;

    // ---- page_XXXX.html ----
    for page_index in 0..page_count {
        let page_no = page_index + 1;
        let chunk_start = page_index * PAGE_SIZE;
        let chunk_end = ((page_index + 1) * PAGE_SIZE).min(ctx.messages.len());
        let chunk = &ctx.messages[chunk_start..chunk_end];

        let mut content = String::new();
        if chunk.is_empty() {
            content.push_str("<div class=\"empty-card\">这个导出范围里没有消息。</div>");
        }
        let mut current_day = String::new();
        for message in chunk {
            let day = format_utc_date(message.date as i64);
            if day != current_day {
                current_day = day.clone();
                content.push_str(&format!(
                    "<div class=\"day-sep\">{}</div>",
                    escape_html(&day)
                ));
            }
            if message.kind == "service" {
                let text = message
                    .service_text
                    .clone()
                    .unwrap_or_else(|| "服务消息".to_string());
                content.push_str(&format!(
                    "<div class=\"service\" id=\"msg-{}\"><span class=\"service-line\"></span><span class=\"service-body\">{} · {}</span><span class=\"service-line\"></span></div>",
                    message.id,
                    escape_html(&text),
                    time_html(message.date)
                ));
                continue;
            }
            let sender_name = message
                .from_name
                .clone()
                .unwrap_or_else(|| ctx.chat_title.to_string());
            let sender_username = message
                .from_id
                .as_deref()
                .and_then(|key| ctx.senders.get(key))
                .and_then(|sender| sender.username.clone());
            let avatar_initial = sender_name
                .chars()
                .find(|c| !c.is_whitespace())
                .map(|c| c.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".to_string());
            let hue = sender_hue(message.from_id.as_deref().unwrap_or(&sender_name));
            let mut body = String::new();
            if let Some(media) = &message.media {
                body.push_str(&render_media(message, media, ctx.statuses));
            }
            let mut meta = Vec::new();
            if let Some(views) = message.views {
                meta.push(format!("{views} 次查看"));
            }
            if let Some(forwards) = message.forwards {
                meta.push(format!("{forwards} 次转发"));
            }
            if message.edit_date.is_some() {
                meta.push("已编辑".to_string());
            }
            if message.pinned {
                meta.push("已置顶".to_string());
            }
            if message.silent {
                meta.push("静音".to_string());
            }
            if let Some(group) = &message.grouped_id {
                meta.push(format!("相册组 #{group}"));
            }
            let meta_html = if meta.is_empty() {
                String::new()
            } else {
                format!(
                    "<div class=\"msg-meta\">{}</div>",
                    escape_html(&meta.join(" · "))
                )
            };
            let text_html = if message.text.is_empty() {
                String::new()
            } else {
                format!(
                    "<div class=\"text\">{}</div>",
                    render_rich_text(&message.text, &message.entities)
                )
            };
            content.push_str(&format!(
                "<article class=\"msg\" id=\"msg-{id}\"><div class=\"msg-head\"><span class=\"avatar\" style=\"--avatar-h:{hue}\">{avatar}</span><div class=\"who\"><span class=\"sender\" style=\"--sender-h:{hue}\">{sender}</span>{handle}<span class=\"time\">{time}</span></div></div><div class=\"msg-body\">{forwarded}{reply}{text}{media_html}</div>{meta_html}</article>",
                id = message.id,
                hue = hue,
                avatar = escape_html(&avatar_initial),
                sender = escape_html(&sender_name),
                handle = sender_username
                    .filter(|u| !u.is_empty())
                    .map(|u| format!("<span class=\"handle\">@{}</span>", escape_html(u.trim_start_matches('@'))))
                    .unwrap_or_default(),
                time = time_html(message.date),
                forwarded = render_forwarded(message, ctx.senders),
                reply = render_reply(message, &replies),
                text = text_html,
                media_html = body,
                meta_html = meta_html,
            ));
        }

        let prev_link = if page_index > 0 {
            format!(
                "<a href=\"page_{:04}.html\">← 上一页</a>",
                page_no - 1
            )
        } else {
            "<span class=\"disabled\">← 上一页</span>".to_string()
        };
        let next_link = if page_no < page_count {
            format!(
                "<a href=\"page_{:04}.html\">下一页 →</a>",
                page_no + 1
            )
        } else {
            "<span class=\"disabled\">下一页 →</span>".to_string()
        };
        let nav_html = format!(
            "<div class=\"topbar\"><a class=\"brand\" href=\"index.html\">{} · 第 {}/{} 页</a><nav><a href=\"index.html\">目录</a>{prev_link}{next_link}</nav></div>",
            escape_html(ctx.chat_title),
            page_no,
            page_count
        );
        let page_html = html_shell(
            &format!(
                "{} · 第 {page_no}/{page_count} 页 · 备份导出",
                ctx.chat_title
            ),
            &hero_html,
            &nav_html,
            &content,
            &footer_html,
        );
        write_atomic(
            &ctx.output_dir.join(format!("page_{page_no:04}.html")),
            page_html.as_bytes(),
        )?;
    }
    Ok(())
}
