use crate::inspector::analyze_youtube_url;
use crate::models::AppSettings;
use crate::toolchain::{apply_media_env, resolve_binaries, silent_command};
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct RecoveredMediaTarget {
    pub download_url: String,
    pub resolved_title: Option<String>,
    pub resolved_uploader: Option<String>,
    pub resolved_duration_secs: Option<f64>,
    pub source_badge: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VersionSignature {
    pub ultra_slowed: bool,
    pub super_slowed: bool,
    pub extreme_slowed: bool,
    pub plain_slowed: bool,
    pub reverb: bool,
    pub sped_up: bool,
    pub instrumental: bool,
    pub live: bool,
    pub cover_or_acoustic: bool,
    pub remix: bool,
    pub extended_loop: bool,
}

pub fn extract_version_signature(title: &str) -> VersionSignature {
    let lower = format!(" {} ", title.to_ascii_lowercase().replace(['(', ')', '[', ']', '-', '_'], " "));

    let ultra_slowed = lower.contains(" ultra slowed ") || lower.contains(" ultraslowed ");
    let super_slowed = lower.contains(" super slowed ") || lower.contains(" superslowed ");
    let extreme_slowed =
        lower.contains(" extremely slowed ") || lower.contains(" mega slowed ");
    let any_slowed = lower.contains(" slowed ") || lower.contains(" slow ");
    let plain_slowed = any_slowed && !ultra_slowed && !super_slowed && !extreme_slowed;

    let reverb = lower.contains(" reverb ");
    let sped_up = lower.contains(" sped up ")
        || lower.contains(" speed up ")
        || lower.contains(" nightcore ")
        || lower.contains(" fast version ");
    let instrumental = lower.contains(" instrumental ")
        || lower.contains(" karaoke ")
        || lower.contains(" acapella ");
    let live = lower.contains(" live ") || lower.contains(" ao vivo ") || lower.contains(" concert ");
    let cover_or_acoustic = lower.contains(" cover ")
        || lower.contains(" acoustic ")
        || lower.contains(" acustico ")
        || lower.contains(" acústico ")
        || lower.contains(" piano version ")
        || lower.contains(" guitar version ");
    let remix =
        lower.contains(" remix ") || lower.contains(" bootleg ") || lower.contains(" vip ");
    let extended_loop = lower.contains(" 1 hour ")
        || lower.contains(" 10 hours ")
        || lower.contains(" 30 minutes ")
        || lower.contains(" 1 hora ")
        || lower.contains(" loop ");

    VersionSignature {
        ultra_slowed,
        super_slowed,
        extreme_slowed,
        plain_slowed,
        reverb,
        sped_up,
        instrumental,
        live,
        cover_or_acoustic,
        remix,
        extended_loop,
    }
}

fn extract_core_tokens(text: &str) -> Vec<String> {
    let stop_words: HashSet<&'static str> = HashSet::from([
        "official",
        "video",
        "audio",
        "music",
        "lyrics",
        "lyric",
        "letra",
        "letras",
        "hd",
        "hq",
        "4k",
        "mv",
        "visualizer",
        "topic",
        "reupload",
        "prod",
        "feat",
        "ft",
        "the",
        "and",
        "for",
        "ultra",
        "super",
        "extremely",
        "mega",
        "slowed",
        "slow",
        "reverb",
        "sped",
        "speed",
        "nightcore",
        "instrumental",
        "karaoke",
        "live",
        "cover",
        "acoustic",
        "remix",
        "youtube",
    ]);

    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .filter(|tok| tok.chars().count() >= 2 && !stop_words.contains(tok))
        .map(str::to_string)
        .collect()
}

pub fn is_placeholder_or_missing_title(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    t.is_empty()
        || t == "vídeo sem título"
        || t == "video sem titulo"
        || t == "[deleted video]"
        || t == "[private video]"
        || t == "deleted video"
        || t == "private video"
        || t == "- youtube"
        || t == "youtube"
        || t.starts_with("vídeo deletado")
}

/// Detecta estritamente se a falha ocorreu porque o vídeo original foi deletado, removido,
/// teve a conta encerrada ou ficou indisponível no YouTube.
pub fn is_recoverable_unavailable_error(error_msg: &str, title: &str) -> bool {
    if is_placeholder_or_missing_title(title) {
        return true;
    }
    let lower = error_msg.to_ascii_lowercase();
    lower.contains("video unavailable")
        || lower.contains("not available")
        || lower.contains("no longer available")
        || lower.contains("has been terminated")
        || lower.contains("removed")
        || lower.contains("copyright")
        || lower.contains("blocked")
        || lower.contains("deleted")
        || lower.contains("private video")
        || lower.contains("this video is private")
}

pub fn is_age_or_login_required_error(error_msg: &str) -> bool {
    let lower = error_msg.to_ascii_lowercase();
    lower.contains("confirm your age")
        || lower.contains("sign in")
        || lower.contains("cookies-from-browser")
        || lower.contains("members-only")
}

/// Avalia um candidato de reupload com trava rigorosa Anti-Confusão:
/// 1. Assinatura de versão (`Super Slowed`, `Ultra Slowed`, `Slowed`, `Instrumental`, `Remix`, `Cover`, `Live`) deve ser idêntica.
/// 2. Se a duração original for conhecida, diferença máxima de `±4.0s` (rejeita loops de 5 min/30 min ou cortes curtos).
/// 3. Tokens centrais do título original devem ter alta cobertura no candidato.
pub fn score_reupload_candidate(
    target_title: &str,
    target_author: Option<&str>,
    target_duration_secs: Option<f64>,
    cand_title: &str,
    cand_author: Option<&str>,
    cand_duration_secs: Option<f64>,
) -> Option<u32> {
    if is_placeholder_or_missing_title(target_title) || is_placeholder_or_missing_title(cand_title)
    {
        return None;
    }

    let target_sig = extract_version_signature(target_title);
    let cand_sig = extract_version_signature(cand_title);

    // Trava 1: Mesma versão exata (exceto `reverb` opcional apenas quando `slowed` já bate e duração é idêntica)
    if target_sig.ultra_slowed != cand_sig.ultra_slowed
        || target_sig.super_slowed != cand_sig.super_slowed
        || target_sig.extreme_slowed != cand_sig.extreme_slowed
        || target_sig.plain_slowed != cand_sig.plain_slowed
        || target_sig.sped_up != cand_sig.sped_up
        || target_sig.instrumental != cand_sig.instrumental
        || target_sig.live != cand_sig.live
        || target_sig.cover_or_acoustic != cand_sig.cover_or_acoustic
        || target_sig.remix != cand_sig.remix
        || target_sig.extended_loop != cand_sig.extended_loop
    {
        return None;
    }

    if !target_sig.reverb && cand_sig.reverb && !target_sig.plain_slowed {
        return None;
    }

    // Trava 2: Duração exata quando conhecida
    let mut duration_bonus = 0u32;
    if let Some(t_dur) = target_duration_secs.filter(|&d| d > 3.0) {
        let c_dur = cand_duration_secs.filter(|&d| d > 3.0)?;
        let diff = (t_dur - c_dur).abs();
        if diff > 4.0 {
            return None;
        }
        duration_bonus = if diff <= 1.5 { 30 } else { 20 };
    } else if let Some(c_dur) = cand_duration_secs {
        // Sem duração conhecida: bloqueia compilações longas (> 9 min) ou trechos curtos (< 35s)
        if !target_sig.extended_loop && !(35.0..=540.0).contains(&c_dur) {
            return None;
        }
    }

    // Trava 3: Cobertura dos tokens principais do título
    let target_tokens = extract_core_tokens(target_title);
    if target_tokens.is_empty() {
        return None;
    }

    let combined_cand = match cand_author {
        Some(a) => format!("{cand_title} {a}"),
        None => cand_title.to_string(),
    };
    let cand_token_set: HashSet<String> = extract_core_tokens(&combined_cand).into_iter().collect();

    let matched_count = target_tokens
        .iter()
        .filter(|tok| cand_token_set.contains(*tok))
        .count();
    let recall = matched_count as f64 / target_tokens.len() as f64;

    let min_recall = if target_duration_secs.is_some() {
        0.75
    } else {
        0.85
    };
    if recall < min_recall {
        return None;
    }

    let mut score = (recall * 60.0).round() as u32 + duration_bonus;

    // Bônus se o artista/canal original também bater
    if let Some(t_auth) = target_author {
        let auth_tokens = extract_core_tokens(t_auth);
        if !auth_tokens.is_empty() {
            let auth_hits = auth_tokens
                .iter()
                .filter(|t| cand_token_set.contains(*t))
                .count();
            if auth_hits > 0 {
                score += 12;
            }
        }
    }

    (score >= 70).then_some(score)
}

#[derive(Debug, Default, Clone)]
struct ArchivedMetadata {
    title: Option<String>,
    author: Option<String>,
    duration_secs: Option<f64>,
    direct_archive_item: Option<String>,
}

async fn query_wayback_and_archive_metadata(video_id: &str) -> ArchivedMetadata {
    let mut meta = ArchivedMetadata::default();

    let Ok(client) = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) OxideDeck/2.0")
        .timeout(Duration::from_secs(8))
        .build()
    else {
        return meta;
    };

    // 1. Verifica coleção direta `archive.org` (ex.: `youtube-<VIDEO_ID>`)
    let ia_url = format!(
        "https://archive.org/advancedsearch.php?q=%22{video_id}%22&fl[]=identifier,title,creator&rows=3&output=json"
    );
    if let Ok(resp) = client.get(&ia_url).send().await {
        if let Ok(val) = resp.json::<Value>().await {
            if let Some(docs) = val
                .get("response")
                .and_then(|r| r.get("docs"))
                .and_then(Value::as_array)
            {
                for doc in docs {
                    let ident = doc.get("identifier").and_then(Value::as_str).unwrap_or("");
                    if ident.contains(video_id) {
                        meta.direct_archive_item =
                            Some(format!("https://archive.org/details/{ident}"));
                        if let Some(t) = doc.get("title").and_then(Value::as_str) {
                            if !is_placeholder_or_missing_title(t) {
                                meta.title = Some(t.to_string());
                            }
                        }
                        break;
                    }
                }
            }
        }
    }

    // 2. Consulta Wayback Machine CDX API para recuperar snapshots HTML da página original do YouTube
    let cdx_url = format!(
        "https://web.archive.org/cdx/search/cdx?url=youtube.com/watch?v={video_id}&output=json&fl=timestamp,statuscode&filter=statuscode:200&limit=4"
    );
    if let Ok(resp) = client.get(&cdx_url).send().await {
        if let Ok(rows) = resp.json::<Vec<Vec<String>>>().await {
            let re_meta_title = Regex::new(r#"<meta\s+name="title"\s+content="([^"]+)""#).ok();
            let re_html_title = Regex::new(r"(?is)<title>(.*?)</title>").ok();
            let re_len = Regex::new(r#""lengthSeconds"\s*:\s*"(\d+)""#).ok();
            let re_author = Regex::new(r#""author"\s*:\s*"([^"]+)""#).ok();

            for row in rows.iter().skip(1) {
                let Some(ts) = row.first() else {
                    continue;
                };
                let snap_url = format!(
                    "https://web.archive.org/web/{ts}id_/https://www.youtube.com/watch?v={video_id}"
                );
                let Ok(snap_resp) = client.get(&snap_url).send().await else {
                    continue;
                };
                let Ok(html) = snap_resp.text().await else {
                    continue;
                };

                if meta.duration_secs.is_none() {
                    if let Some(re) = &re_len {
                        if let Some(cap) = re.captures(&html) {
                            if let Ok(secs) = cap[1].parse::<f64>() {
                                if secs > 0.0 {
                                    meta.duration_secs = Some(secs);
                                }
                            }
                        }
                    }
                }

                if meta.author.is_none() {
                    if let Some(re) = &re_author {
                        if let Some(cap) = re.captures(&html) {
                            let a = html_unescape(cap[1].trim());
                            if !a.is_empty() {
                                meta.author = Some(a);
                            }
                        }
                    }
                }

                if meta.title.is_none() {
                    let mut candidate_title = re_meta_title
                        .as_ref()
                        .and_then(|re| re.captures(&html))
                        .map(|c| html_unescape(c[1].trim()));

                    if candidate_title.is_none() {
                        candidate_title = re_html_title
                            .as_ref()
                            .and_then(|re| re.captures(&html))
                            .map(|c| {
                                html_unescape(
                                    c[1].trim()
                                        .trim_end_matches("- YouTube")
                                        .trim(),
                                )
                            });
                    }

                    if let Some(t) = candidate_title {
                        if !is_placeholder_or_missing_title(&t) {
                            meta.title = Some(t);
                        }
                    }
                }

                if meta.title.is_some() && meta.duration_secs.is_some() {
                    break;
                }
            }
        }
    }

    meta
}

fn html_unescape(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("\\u0026", "&")
}

/// Tenta recuperar um vídeo deletado/indisponível:
/// 1. Espelho direto no Wayback Machine (`ytarchive:<id>`) ou `archive.org/details/youtube-<id>`.
/// 2. Recuperação forense do título + canal + duração exata via Wayback CDX.
/// 3. Busca verificada de reupload (YouTube + SoundCloud) exigindo mesma assinatura de versão e duração.
pub async fn recover_unavailable_video(
    original_url: &str,
    known_title: &str,
    known_uploader: Option<&str>,
    known_duration_secs: Option<f64>,
    settings: &AppSettings,
    _config_dir: &Path,
) -> Option<RecoveredMediaTarget> {
    let bins = resolve_binaries(settings);
    let video_id = analyze_youtube_url(original_url)
        .ok()
        .and_then(|a| a.video_id)?;

    // Passo 1: Testa se o próprio binário de vídeo foi arquivado no Wayback Machine (`ytarchive:<id>`)
    {
        let mut wb_cmd = silent_command(&bins.ytdlp);
        apply_media_env(&mut wb_cmd, &bins);
        wb_cmd.args([
            "--no-warnings",
            "--simulate",
            "--print",
            "%(title)s|||%(uploader)s|||%(duration)s",
            &format!("ytarchive:{video_id}"),
        ]);

        if let Ok(Ok(out)) =
            tokio::time::timeout(Duration::from_secs(12), wb_cmd.output()).await
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let first_line = text.lines().next().unwrap_or("");
                let mut sp = first_line.split("|||");
                let t = sp
                    .next()
                    .map(str::trim)
                    .filter(|s| !is_placeholder_or_missing_title(s))
                    .map(str::to_string);
                let u = sp
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && *s != "NA")
                    .map(str::to_string);
                let d = sp.next().and_then(|s| s.trim().parse::<f64>().ok());

                return Some(RecoveredMediaTarget {
                    download_url: format!("ytarchive:{video_id}"),
                    resolved_title: t,
                    resolved_uploader: u,
                    resolved_duration_secs: d.or(known_duration_secs),
                    source_badge: "Wayback Machine (Original)".into(),
                });
            }
        }
    }

    // Passo 2: Recupera metadados originais (título, autor, duração exata) via Wayback CDX / Archive.org
    let archived = query_wayback_and_archive_metadata(&video_id).await;

    if let Some(ia_direct_url) = archived.direct_archive_item {
        return Some(RecoveredMediaTarget {
            download_url: ia_direct_url,
            resolved_title: archived.title,
            resolved_uploader: archived.author,
            resolved_duration_secs: archived.duration_secs.or(known_duration_secs),
            source_badge: "Internet Archive (Original)".into(),
        });
    }

    let effective_title = if !is_placeholder_or_missing_title(known_title) {
        known_title.to_string()
    } else if let Some(wb_title) = archived.title.clone() {
        wb_title
    } else {
        // Sem título original confiável: não chuta música aleatória para jamais confundir!
        return None;
    };

    let effective_author = known_uploader
        .filter(|u| !u.trim().is_empty())
        .map(str::to_string)
        .or(archived.author.clone());

    let effective_duration = known_duration_secs
        .filter(|&d| d > 3.0)
        .or(archived.duration_secs);

    // Passo 3: Busca candidatos de reupload no YouTube e SoundCloud e aplica o filtro Anti-Confusão
    let clean_author_for_query = effective_author
        .as_deref()
        .map(|a| a.replace("- Topic", "").trim().to_string())
        .unwrap_or_default();

    let search_query = if !clean_author_for_query.is_empty()
        && !effective_title
            .to_lowercase()
            .contains(&clean_author_for_query.to_lowercase())
    {
        format!("{clean_author_for_query} {effective_title}")
    } else {
        effective_title.clone()
    };

    for (prefix, provider_label) in [
        ("ytsearch10", "Reupload YouTube Verificado"),
        ("scsearch5", "Mirror SoundCloud Verificado"),
    ] {
        let mut search_cmd = silent_command(&bins.ytdlp);
        apply_media_env(&mut search_cmd, &bins);
        search_cmd.args([
            "--no-warnings",
            "--flat-playlist",
            "-J",
            &format!("{prefix}:{search_query}"),
        ]);

        let Ok(Ok(out)) =
            tokio::time::timeout(Duration::from_secs(14), search_cmd.output()).await
        else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) else {
            continue;
        };
        let Some(entries) = json.get("entries").and_then(Value::as_array) else {
            continue;
        };

        let mut best_match: Option<(u32, String, Option<String>, Option<f64>)> = None;

        for entry in entries {
            let cand_id = entry.get("id").and_then(Value::as_str).unwrap_or("");
            if cand_id == video_id {
                continue;
            }
            let cand_title = entry.get("title").and_then(Value::as_str).unwrap_or("");
            let cand_author = entry
                .get("channel")
                .or_else(|| entry.get("uploader"))
                .and_then(Value::as_str);
            let cand_dur = entry.get("duration").and_then(Value::as_f64);

            let cand_url = entry
                .get("url")
                .or_else(|| entry.get("webpage_url"))
                .and_then(Value::as_str)
                .map(|u| {
                    if u.starts_with("http") {
                        u.to_string()
                    } else {
                        format!("https://www.youtube.com/watch?v={cand_id}")
                    }
                })
                .unwrap_or_default();

            if cand_url.is_empty() {
                continue;
            }

            if let Some(score) = score_reupload_candidate(
                &effective_title,
                effective_author.as_deref(),
                effective_duration,
                cand_title,
                cand_author,
                cand_dur,
            ) {
                if best_match
                    .as_ref()
                    .map(|(best_s, _, _, _)| score > *best_s)
                    .unwrap_or(true)
                {
                    best_match = Some((
                        score,
                        cand_url,
                        cand_author.map(str::to_string),
                        cand_dur,
                    ));
                }
            }
        }

        if let Some((_, best_url, best_author, best_dur)) = best_match {
            let badge = if archived.title.is_some() || archived.duration_secs.is_some() {
                format!("Wayback + {provider_label}")
            } else {
                provider_label.to_string()
            };

            return Some(RecoveredMediaTarget {
                download_url: best_url,
                resolved_title: Some(effective_title),
                resolved_uploader: effective_author.or(best_author),
                resolved_duration_secs: effective_duration.or(best_dur),
                source_badge: badge,
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anti_confusion_matcher_distinguishes_super_slowed_from_ultra_slowed_and_normal() {
        let target_title = "NO ERA AMOR (Super Slowed)";
        let target_author = Some("DJ Asul - Topic");
        let target_dur = Some(104.0);

        // 1. Deve aceitar o reupload oficial idêntico (105s, Super Slowed, DJ Asul)
        let exact = score_reupload_candidate(
            target_title,
            target_author,
            target_dur,
            "NO ERA AMOR (Super Slowed)",
            Some("DJ Asul"),
            Some(105.0),
        );
        assert!(exact.is_some(), "exact super slowed 105s must match");

        // 2. Deve REJEITAR a versão normal de 107s (mesma música, mas sem Super Slowed!)
        let normal_version = score_reupload_candidate(
            target_title,
            target_author,
            target_dur,
            "DJ Asul - NO ERA AMOR (Lyrics)",
            Some("MusicLoudz"),
            Some(107.0),
        );
        assert_eq!(normal_version, None, "must reject non-slowed version");

        // 3. Deve REJEITAR a versão Ultra Slowed (118s)
        let ultra_version = score_reupload_candidate(
            target_title,
            target_author,
            target_dur,
            "NO ERA AMOR (Ultra Slowed)",
            Some("DJ Asul"),
            Some(118.0),
        );
        assert_eq!(ultra_version, None, "must reject ultra slowed when target is super slowed");

        // 4. Deve REJEITAR loop estendido de 313s mesmo com mesmo nome
        let extended_loop = score_reupload_candidate(
            target_title,
            target_author,
            target_dur,
            "NO ERA AMOR (Super Slowed)",
            Some("SUKA."),
            Some(313.0),
        );
        assert_eq!(extended_loop, None, "must reject 313s extended loop");
    }

    #[test]
    fn anti_confusion_matcher_rejects_cover_live_or_instrumental_for_clean_track() {
        let target = "Arctic Monkeys - Do I Wanna Know";
        assert_eq!(
            score_reupload_candidate(
                target,
                Some("Arctic Monkeys"),
                Some(272.0),
                "Arctic Monkeys - Do I Wanna Know (Acoustic Cover)",
                Some("Cover Channel"),
                Some(271.0),
            ),
            None
        );
        assert_eq!(
            score_reupload_candidate(
                target,
                Some("Arctic Monkeys"),
                Some(272.0),
                "Arctic Monkeys - Do I Wanna Know (Instrumental)",
                Some("Karaoke"),
                Some(272.0),
            ),
            None
        );
    }

    #[tokio::test]
    #[ignore]
    async fn live_wayback_recovery_smoke_for_deleted_super_slowed_track() {
        let settings = AppSettings::default();
        let config_dir = std::env::temp_dir().join("oxide_deck_test_cfg");
        let recovered = recover_unavailable_video(
            "https://www.youtube.com/watch?v=xflREqoH8To",
            "Vídeo sem título",
            None,
            None,
            &settings,
            &config_dir,
        )
        .await
        .expect("live Wayback CDX + strict reupload hunter must rescue xflREqoH8To");

        println!(
            "LIVE RECOVERED => url={} | title={:?} | uploader={:?} | dur={:?} | badge={}",
            recovered.download_url,
            recovered.resolved_title,
            recovered.resolved_uploader,
            recovered.resolved_duration_secs,
            recovered.source_badge
        );

        let title = recovered.resolved_title.unwrap_or_default();
        assert!(
            title.to_lowercase().contains("no era amor"),
            "must recover exact original title from Wayback CDX: got {title}"
        );
        let dur = recovered.resolved_duration_secs.unwrap_or(0.0);
        assert!(
            (dur - 104.0).abs() <= 4.0,
            "must lock duration near 104s (got {dur}s)"
        );
    }
}
