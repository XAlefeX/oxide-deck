use crate::auth::apply_youtube_auth_args;
use crate::models::{AppError, AppSettings, InspectedMedia, PlaylistEntry};
use crate::recovery::{
    is_placeholder_or_missing_title, is_recoverable_unavailable_error, recover_unavailable_video,
};
use crate::toolchain::{apply_media_env, resolve_binaries, silent_command};
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct UrlAnalysis {
    pub normalized_url: String,
    pub video_id: Option<String>,
    pub list_id: Option<String>,
    pub timestamp_secs: Option<f64>,
    pub is_pure_playlist_path: bool,
    pub is_auto_radio_mix: bool,
}

fn extract_query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

pub fn parse_yt_timestamp_param(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Ok(plain) = s.trim_end_matches('s').parse::<f64>() {
        if plain.is_finite() && plain > 0.0 && !s.contains('m') && !s.contains('h') {
            return Some(plain);
        }
    }

    let mut total = 0.0_f64;
    let mut num_buf = String::new();
    let mut matched_unit = false;

    for ch in s.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            num_buf.push(ch);
        } else if matches!(ch, 'h' | 'm' | 's') {
            let val = num_buf.parse::<f64>().ok()?;
            num_buf.clear();
            matched_unit = true;
            match ch {
                'h' => total += val * 3600.0,
                'm' => total += val * 60.0,
                's' => total += val,
                _ => {}
            }
        } else {
            return None;
        }
    }

    if !num_buf.is_empty() {
        let val = num_buf.parse::<f64>().ok()?;
        total += val;
    }

    (matched_unit && total > 0.0).then_some(total)
}

pub fn analyze_youtube_url(raw: &str) -> Result<UrlAnalysis, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidUrl("Cole um link válido do YouTube.".into()));
    }

    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("youtube.com/")
        || trimmed.starts_with("www.youtube.com/")
        || trimmed.starts_with("m.youtube.com/")
        || trimmed.starts_with("music.youtube.com/")
        || trimmed.starts_with("youtu.be/")
    {
        format!("https://{trimmed}")
    } else {
        return Err(AppError::InvalidUrl(
            "O endereço precisa ser um link do YouTube ou YouTube Music.".into(),
        ));
    };

    let without_frag = with_scheme.split('#').next().unwrap_or(&with_scheme);
    let (path_part, query_opt) = match without_frag.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (without_frag, None),
    };

    let lower_path = path_part.to_ascii_lowercase();
    let is_yt = lower_path.contains("youtube.com") || lower_path.contains("youtu.be");
    if !is_yt {
        return Err(AppError::InvalidUrl(
            "Apenas links do YouTube (vídeos, Shorts, Music e playlists) são aceitos aqui.".into(),
        ));
    }

    let mut video_id = query_opt
        .and_then(|q| extract_query_param(q, "v"))
        .map(str::to_string);
    let list_id = query_opt
        .and_then(|q| extract_query_param(q, "list"))
        .map(str::to_string);
    let timestamp_secs = query_opt
        .and_then(|q| extract_query_param(q, "t").or_else(|| extract_query_param(q, "start")))
        .and_then(parse_yt_timestamp_param);

    if video_id.is_none() {
        if let Some(idx) = lower_path.find("youtu.be/") {
            let rest = &path_part[idx + "youtu.be/".len()..];
            let seg = rest.split('/').next().unwrap_or("");
            if !seg.is_empty() {
                video_id = Some(seg.to_string());
            }
        } else {
            for marker in ["/shorts/", "/live/", "/embed/"] {
                if let Some(idx) = lower_path.find(marker) {
                    let rest = &path_part[idx + marker.len()..];
                    let seg = rest.split('/').next().unwrap_or("");
                    if !seg.is_empty() {
                        video_id = Some(seg.to_string());
                        break;
                    }
                }
            }
        }
    }

    let is_pure_playlist_path =
        lower_path.ends_with("/playlist") || (video_id.is_none() && list_id.is_some());
    let is_auto_radio_mix = list_id
        .as_deref()
        .map(|l| l.starts_with("RD"))
        .unwrap_or(false);

    Ok(UrlAnalysis {
        normalized_url: without_frag.to_string(),
        video_id,
        list_id,
        timestamp_secs,
        is_pure_playlist_path,
        is_auto_radio_mix,
    })
}

fn pick_best_thumbnail(v: &Value, fallback_id: Option<&str>) -> Option<String> {
    if let Some(t) = v.get("thumbnail").and_then(Value::as_str) {
        if t.starts_with("http") {
            return Some(t.to_string());
        }
    }
    if let Some(arr) = v.get("thumbnails").and_then(Value::as_array) {
        if let Some(last) = arr
            .iter()
            .rev()
            .find_map(|item| item.get("url").and_then(Value::as_str))
        {
            if last.starts_with("http") {
                return Some(last.to_string());
            }
        }
    }
    fallback_id
        .filter(|id| id.len() == 11)
        .map(|id| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"))
}

pub async fn inspect_youtube_media(
    raw_url: &str,
    prefer_playlist: Option<bool>,
    settings: &AppSettings,
    config_dir: &Path,
) -> Result<InspectedMedia, AppError> {
    let hint = analyze_youtube_url(raw_url)?;
    let bins = resolve_binaries(settings);

    let has_video_and_playlist = hint.video_id.is_some() && hint.list_id.is_some();
    let single_video_url = hint
        .video_id
        .as_ref()
        .map(|vid| format!("https://www.youtube.com/watch?v={vid}"));
    let playlist_url = hint
        .list_id
        .as_ref()
        .map(|lid| format!("https://www.youtube.com/playlist?list={lid}"));

    let inspect_as_playlist = if hint.is_pure_playlist_path {
        true
    } else if has_video_and_playlist {
        prefer_playlist.unwrap_or(!hint.is_auto_radio_mix)
    } else {
        false
    };

    let target_url = if inspect_as_playlist {
        playlist_url.as_deref().unwrap_or(&hint.normalized_url)
    } else {
        single_video_url.as_deref().unwrap_or(&hint.normalized_url)
    };

    let mut cmd = silent_command(&bins.ytdlp);
    apply_media_env(&mut cmd, &bins);
    apply_youtube_auth_args(&mut cmd, settings, config_dir);
    cmd.args([
        "-J",
        "--no-warnings",
        "--no-colors",
        "--remote-components",
        "ejs:github",
    ]);

    if inspect_as_playlist {
        cmd.args(["--flat-playlist", "--yes-playlist"]);
    } else {
        cmd.arg("--no-playlist");
    }
    cmd.arg(target_url);

    let output = cmd.output().await.map_err(|e| {
        AppError::MissingTool(format!(
            "Não foi possível executar o yt-dlp ({}): {e}",
            bins.ytdlp.display()
        ))
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .unwrap_or("Falha ao consultar o YouTube.")
            .replace("ERROR: ", "");

        // Se for um link único deletado/indisponível e o modo de recuperação estiver ligado, resgata via Wayback + Reupload!
        if !inspect_as_playlist
            && settings.auto_recover_deleted
            && is_recoverable_unavailable_error(&msg, "")
        {
            if let Some(rec) =
                recover_unavailable_video(target_url, "", None, None, settings, config_dir).await
            {
                let vid = hint
                    .video_id
                    .clone()
                    .unwrap_or_else(|| "recovered".to_string());
                let title = rec
                    .resolved_title
                    .unwrap_or_else(|| format!("Vídeo Recuperado ({vid})"));
                let uploader = Some(format!(
                    "{} · {}",
                    rec.source_badge,
                    rec.resolved_uploader.as_deref().unwrap_or("Arquivo")
                ));
                let entry = PlaylistEntry {
                    index: 1,
                    id: vid.clone(),
                    title: title.clone(),
                    url: rec.download_url,
                    duration_secs: rec.resolved_duration_secs,
                    uploader: uploader.clone(),
                    thumbnail: Some(format!("https://i.ytimg.com/vi/{vid}/mqdefault.jpg")),
                    is_unavailable: true,
                };
                return Ok(InspectedMedia {
                    is_playlist: false,
                    has_video_and_playlist,
                    single_video_url,
                    playlist_url,
                    url_timestamp_secs: hint.timestamp_secs,
                    id: vid,
                    title,
                    uploader,
                    thumbnail: entry.thumbnail.clone(),
                    duration_secs: rec.resolved_duration_secs,
                    item_count: 1,
                    unavailable_count: 1,
                    available_heights: vec![1080, 720, 480, 360],
                    items: vec![entry],
                });
            }
        }

        return Err(AppError::InspectFailed(msg));
    }

    let root: Value = serde_json::from_slice(&output.stdout)?;
    let is_playlist_json = root
        .get("_type")
        .and_then(Value::as_str)
        .map(|t| t == "playlist" || t == "multi_video")
        .unwrap_or(false)
        || root.get("entries").is_some();

    if is_playlist_json {
        let playlist_id = root
            .get("id")
            .and_then(Value::as_str)
            .or(hint.list_id.as_deref())
            .unwrap_or("playlist")
            .to_string();
        let playlist_title = root
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Playlist do YouTube")
            .to_string();
        let uploader = root
            .get("uploader")
            .or_else(|| root.get("channel"))
            .and_then(Value::as_str)
            .map(str::to_string);

        let entries_arr = root
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut items = Vec::with_capacity(entries_arr.len());
        let mut total_duration = 0.0_f64;
        let mut has_duration = false;
        let mut unavailable_count = 0usize;

        for entry in entries_arr {
            if entry.is_null() {
                continue;
            }
            let id = entry
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let raw_title = entry
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Vídeo sem título");

            let is_unavail = is_placeholder_or_missing_title(raw_title)
                || entry.get("availability").and_then(Value::as_str) == Some("unavailable");

            if is_unavail {
                // Se nem ID existe, não há como recuperar; se há ID, mantém na lista para o motor Wayback/Reupload resgatar!
                if id.is_empty() {
                    continue;
                }
                unavailable_count += 1;
            }

            let display_title = if is_placeholder_or_missing_title(raw_title) {
                "Vídeo sem título".to_string()
            } else {
                raw_title.to_string()
            };

            let raw_entry_url = entry
                .get("url")
                .or_else(|| entry.get("webpage_url"))
                .and_then(Value::as_str)
                .unwrap_or("");

            let url = if raw_entry_url.starts_with("http") {
                raw_entry_url.to_string()
            } else if !id.is_empty() {
                format!("https://www.youtube.com/watch?v={id}")
            } else {
                continue;
            };

            let duration_secs = entry.get("duration").and_then(Value::as_f64);
            if let Some(d) = duration_secs {
                total_duration += d;
                has_duration = true;
            }

            let entry_uploader = entry
                .get("uploader")
                .or_else(|| entry.get("channel"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| uploader.clone());

            let thumb = pick_best_thumbnail(&entry, (!id.is_empty()).then_some(id.as_str()));
            let idx = items.len() + 1;

            items.push(PlaylistEntry {
                index: idx,
                id: if id.is_empty() {
                    format!("item-{idx}")
                } else {
                    id
                },
                title: display_title,
                url,
                duration_secs,
                uploader: entry_uploader,
                thumbnail: thumb,
                is_unavailable: is_unavail,
            });
        }

        if items.is_empty() {
            return Err(AppError::InspectFailed(
                "A playlist está vazia ou inacessível.".into(),
            ));
        }

        let cover_thumb = pick_best_thumbnail(&root, None)
            .or_else(|| items.first().and_then(|i| i.thumbnail.clone()));

        Ok(InspectedMedia {
            is_playlist: true,
            has_video_and_playlist,
            single_video_url,
            playlist_url,
            url_timestamp_secs: None,
            id: playlist_id,
            title: playlist_title,
            uploader,
            thumbnail: cover_thumb,
            duration_secs: has_duration.then_some(total_duration),
            item_count: items.len(),
            unavailable_count,
            available_heights: vec![2160, 1440, 1080, 720, 480, 360],
            items,
        })
    } else {
        let id = root
            .get("id")
            .and_then(Value::as_str)
            .or(hint.video_id.as_deref())
            .unwrap_or("video")
            .to_string();
        let title = root
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Vídeo do YouTube")
            .to_string();
        let uploader = root
            .get("uploader")
            .or_else(|| root.get("channel"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let duration_secs = root.get("duration").and_then(Value::as_f64);
        let thumbnail = pick_best_thumbnail(&root, Some(&id));

        let mut heights: Vec<u32> = root
            .get("formats")
            .and_then(Value::as_array)
            .map(|formats| {
                formats
                    .iter()
                    .filter(|f| {
                        f.get("vcodec")
                            .and_then(Value::as_str)
                            .map(|vc| vc != "none")
                            .unwrap_or(false)
                    })
                    .filter_map(|f| f.get("height").and_then(Value::as_u64))
                    .map(|h| h as u32)
                    .filter(|&h| h >= 144)
                    .collect()
            })
            .unwrap_or_default();

        heights.sort_unstable_by(|a, b| b.cmp(a));
        heights.dedup();

        let webpage_url = root
            .get("webpage_url")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| single_video_url.clone())
            .unwrap_or_else(|| hint.normalized_url.clone());

        let single_entry = PlaylistEntry {
            index: 1,
            id: id.clone(),
            title: title.clone(),
            url: webpage_url,
            duration_secs,
            uploader: uploader.clone(),
            thumbnail: thumbnail.clone(),
            is_unavailable: false,
        };

        Ok(InspectedMedia {
            is_playlist: false,
            has_video_and_playlist,
            single_video_url,
            playlist_url,
            url_timestamp_secs: hint.timestamp_secs,
            id,
            title,
            uploader,
            thumbnail,
            duration_secs,
            item_count: 1,
            unavailable_count: 0,
            available_heights: heights,
            items: vec![single_entry],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyze_youtube_url_detects_single_playlist_hybrid_and_timestamp() {
        let single = analyze_youtube_url("https://www.youtube.com/watch?v=WqYWMJ5BVyY&t=1535s")
            .expect("valid single with t");
        assert_eq!(single.video_id.as_deref(), Some("WqYWMJ5BVyY"));
        assert_eq!(single.timestamp_secs, Some(1535.0));

        assert_eq!(parse_yt_timestamp_param("1h02m05s"), Some(3725.0));
        assert_eq!(parse_yt_timestamp_param("25m35s"), Some(1535.0));

        let playlist = analyze_youtube_url(
            "https://www.youtube.com/playlist?list=PL1234567890ABCDEF",
        )
        .expect("valid playlist");
        assert_eq!(playlist.video_id, None);
        assert_eq!(playlist.list_id.as_deref(), Some("PL1234567890ABCDEF"));
        assert!(playlist.is_pure_playlist_path);
    }

    #[test]
    fn analyze_youtube_url_rejects_non_youtube_domains() {
        assert!(analyze_youtube_url("https://example.com/video.mp4").is_err());
        assert!(analyze_youtube_url("   ").is_err());
    }
}
