//! Playing, its options, the volume, the TV itself, the queue, the video on
//! the TV, and what lies over the picture.

use super::*;
use crate::player::{Options, Show, VideoChange};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/player/play", post(play))
        .route("/player/pause", post(pause))
        .route("/player/toggle", post(toggle))
        .route("/player/stop", post(stop))
        .route("/player/next", post(next))
        .route("/player/previous", post(previous))
        .route("/player/seek", post(seek))
        .route("/player/options", put(options))
        .route("/player/upmix", get(upmix_info))
        .route("/player/speaker-test", post(speaker_test))
        .route("/player/video", put(video_change))
        .route("/player/video-modes", get(video_modes))
        .route("/player/overlay", put(overlay_show).delete(overlay_hide))
        .route("/volume/{cmd}", post(volume))
        .route("/tv-power/{cmd}", post(tv_power))
        .route("/queue", get(queue).post(queue_add).delete(queue_clear))
        .route("/queue/{item}", delete(queue_remove))
        .route("/queue/{item}/move", post(queue_move))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayReq {
    item_id: Option<u64>,
    #[serde(default)]
    force: bool,
}

async fn play(State(app): State<AppState>, Body(r): Body<PlayReq>) -> ApiResult {
    app.player.play(r.item_id, r.force).await?;
    status_now(&app)
}

async fn pause(State(app): State<AppState>, who: Caller) -> ApiResult {
    tracing::info!("pause, asked for by {who}");
    app.player.pause().await;
    status_now(&app)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForceReq {
    #[serde(default)]
    force: bool,
}

async fn toggle(State(app): State<AppState>, who: Caller, Body(r): Body<ForceReq>) -> ApiResult {
    tracing::info!("play or pause, asked for by {who}");
    app.player.toggle(r.force).await?;
    status_now(&app)
}

async fn stop(State(app): State<AppState>, who: Caller) -> ApiResult {
    app.player.stop(&who.to_string()).await;
    status_now(&app)
}

async fn next(State(app): State<AppState>) -> ApiResult {
    app.player.next().await?;
    status_now(&app)
}

async fn previous(State(app): State<AppState>) -> ApiResult {
    app.player.previous().await?;
    status_now(&app)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SeekReq {
    position_ms: u64,
}

async fn seek(State(app): State<AppState>, Body(r): Body<SeekReq>) -> ApiResult {
    app.player.seek(r.position_ms).await?;
    status_now(&app)
}

async fn options(State(app): State<AppState>, Body(o): Body<Options>) -> ApiResult {
    app.player.set_options(o).await?;
    status_now(&app)
}

/// The upmix presets and adjustable fields, for building a settings screen.
async fn upmix_info(State(app): State<AppState>) -> ApiResult {
    use prmp_audio::UpmixParams;
    let st = app.player.upmix_state();
    let presets: Vec<Value> = UpmixParams::PRESETS
        .iter()
        .map(|n| json!({"name": n, "params": crate::player::upmix_json(&UpmixParams::preset(n).unwrap())}))
        .collect();
    let fields: Vec<Value> = UpmixParams::FIELDS
        .iter()
        .map(|f| json!({"name": f.name, "min": f.min, "max": f.max, "step": f.step, "unit": f.unit}))
        .collect();
    Ok(Json(json!({
        "presets": presets,
        "fields": fields,
        "current": st.0,
        "params": crate::player::upmix_json(&st.1),
        "custom": st.2,
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpeakerTestReq {
    channel: String,
    #[serde(default)]
    force: bool,
}

async fn speaker_test(State(app): State<AppState>, Body(r): Body<SpeakerTestReq>) -> ApiResult {
    app.player.speaker_test(&r.channel, r.force).await?;
    status_now(&app)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VolumeQuery {
    target: Option<String>,
}

async fn volume(State(app): State<AppState>, Path(cmd): Path<String>, Query(q): Query<VolumeQuery>) -> ApiResult {
    app.player.volume(&cmd, q.target.as_deref()).await?;
    status_now(&app)
}

/// The TV itself: `on` (showing the player), `off` (standby) or `toggle`,
/// by HDMI-CEC (0.8.33).
async fn tv_power(State(app): State<AppState>, who: Caller, Path(cmd): Path<String>) -> ApiResult {
    let on = match cmd.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        "toggle" => None,
        _ => return Err(ApiError::bad("on, off or toggle")),
    };
    tracing::info!("TV {cmd}, asked for by {who}");
    app.player.tv_power(on).await?;
    status_now(&app)
}

// ---- queue ----

async fn queue(State(app): State<AppState>) -> ApiResult {
    Ok(Json(app.player.queue()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddReq {
    #[serde(default)]
    tracks: Vec<i64>,
    album: Option<String>,
    #[serde(default)]
    mode: AddMode,
    #[serde(default)]
    play: bool,
    #[serde(default)]
    force: bool,
}

async fn queue_add(State(app): State<AppState>, Body(r): Body<AddReq>) -> ApiResult {
    let mut tracks = r.tracks;
    if tracks.len() > 50_000 {
        return Err(ApiError::bad("too many tracks"));
    }
    if let Some(a) = &r.album {
        tracks.extend(app.player.lib.album_tracks(a)?.into_iter().map(|t| t.id));
    }
    let (version, first_item) = app.player.queue_add(tracks, r.mode, r.play, r.force).await?;
    Ok(Json(json!({"version": version, "first_item": first_item})))
}

async fn queue_move(State(app): State<AppState>, Path(item): Path<u64>, Body(r): Body<MoveReq>) -> ApiResult {
    app.player.queue_move(item, r.to).await?;
    ok()
}

async fn queue_remove(State(app): State<AppState>, Path(item): Path<u64>) -> ApiResult {
    app.player.queue_remove(item).await?;
    ok()
}

async fn queue_clear(State(app): State<AppState>) -> ApiResult {
    app.player.queue_clear().await;
    ok()
}

// ---- the video on the TV, and what lies over it ----

/// Change the video on the TV: its tracks, chapter, title, picture.
async fn video_change(State(app): State<AppState>, Body(r): Body<VideoChange>) -> ApiResult {
    app.player.video_change(r).await?;
    status_now(&app)
}

/// The display modes the TV offers (for the video mode setting).
async fn video_modes(State(app): State<AppState>) -> ApiResult {
    let videos = app.player.videos().ok_or(Off(Part::Videos))?;
    let setting = videos.video_mode.lock().unwrap().clone();
    let (connector, modes) = match videos.output().await {
        Some(o) => {
            let mut seen = std::collections::HashSet::new();
            let modes: Vec<Value> = o
                .modes
                .iter()
                .filter(|m| !m.interlaced && seen.insert(m.name()))
                .map(|m| {
                    json!({"name": m.name(), "width": m.width, "height": m.height,
                           "refresh": (m.refresh * 1000.0).round() / 1000.0, "preferred": m.preferred})
                })
                .collect();
            (Some(o.connector), modes)
        }
        None => (None, Vec::new()),
    };
    Ok(Json(json!({"setting": setting, "connector": connector, "modes": modes})))
}

#[derive(Deserialize)]
struct OverlayReq {
    #[serde(default)]
    force: bool,
    #[serde(flatten)]
    what: Show,
}

/// Show the TV guide, teletext or an information page over the picture (or
/// on the black screen), in place of what is there.
async fn overlay_show(State(app): State<AppState>, Body(r): Body<OverlayReq>) -> ApiResult {
    app.player.overlay_show(r.what, r.force).await?;
    status_now(&app)
}

/// Close it.
async fn overlay_hide(State(app): State<AppState>) -> ApiResult {
    app.player.layer_close();
    status_now(&app)
}
