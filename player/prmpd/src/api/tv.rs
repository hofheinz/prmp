//! Live TV: the channels, the TV guide, teletext and recordings.

use super::*;
use crate::guide_images::ImageError;
use crate::player::tv_ctl::Pick;
use crate::reach::Verdict;
use crate::tv::{Channels, ImportMode, ListError};
use crate::tv_guide_update::StartError;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/tv/channels", get(channels).post(channel_add))
        .route("/tv/channels/import", post(import).layer(DefaultBodyLimit::max(crate::tv::MAX_PLAYLIST_BYTES)))
        .route("/tv/channels/{id}", put(channel_put).delete(channel_delete))
        .route("/tv/channels/{id}/move", post(channel_move))
        .route("/tv/play", post(play))
        .route("/tv/guide", get(guide).delete(guide_delete))
        .route("/tv/guide/day", get(guide_day))
        .route("/tv/guide/search", get(guide_search))
        .route("/tv/guide/channels", get(guide_channels))
        .route("/tv/guide/images/{id}", get(guide_image))
        .route("/tv/guide/mediathek", get(guide_mediathek))
        .route("/tv/guide/source", get(guide_source).put(guide_source_put))
        .route("/tv/guide/update", post(guide_update))
        .route("/tv/guide/dvb", get(guide_dvb_test))
        .route("/tv/teletext", get(teletext))
        .route("/tv/teletext/page/{n}", get(teletext_page))
        .route("/tv/teletext/step", get(teletext_step))
        .route("/recordings", get(recordings).post(recording_add))
        .route("/recordings/{id}", delete(recording_delete))
        .route("/recordings/{id}/stop", post(recording_stop))
        .route("/recordings/{id}/play", post(recording_play))
}

fn channels_changed(app: &AppState) {
    app.player.emit(json!({"type": "tv"}));
}

// ---- the channels ----

/// The channels, each with what runs now and next (from the guide).
async fn channels(State(app): State<AppState>) -> ApiResult {
    let ch = app.player.channels()?;
    let list = blocking(move || ch.list().map_err(internal)).await?;
    let current = app.player.videos().and_then(|v| v.active()).and_then(|a| a.channel.map(|c| c.id));
    let ch = app.player.channels()?;
    let last = ch.last();
    let guide = ch.guide.get();
    let at = crate::clock::now();
    let list: Vec<Value> = list
        .into_iter()
        .map(|c| {
            let upcoming = guide.upcoming(c.id, at, 3);
            let mut v = json!(c);
            if !upcoming.is_empty() {
                v["upcoming"] = json!(upcoming);
            }
            v
        })
        .collect();
    Ok(Json(json!({
        "channels": list,
        "current": current,
        "last": last,
        "guide": {"fetched": guide.fetched, "source": guide.source},
    })))
}

impl From<ListError> for ApiError {
    fn from(e: ListError) -> Self {
        match e {
            ListError::Bad(m) => Self::bad(m),
            ListError::NotFound => Self::not_found(),
            ListError::Db(_) => internal(e),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct ImportQuery {
    mode: ImportMode,
    /// The playlist's address (http or https): the player downloads it
    /// (as with the TV guide) instead of taking the request body.
    url: Option<String>,
}

/// Take an M3U playlist's channels: as the list (`mode=replace`, the
/// default) or added to its end (`mode=add`: those not in it yet). The
/// playlist is the body, or with `url=` downloaded by the player (503
/// `downloads_off`, 502 `download_failed`).
async fn import(State(app): State<AppState>, _: Admin, Query(q): Query<ImportQuery>, Raw(b): Raw) -> ApiResult {
    let ch = app.player.channels()?;
    let text = match q.url {
        Some(url) => {
            if !crate::util::web_url(&url) {
                return Err(ApiError::bad("the playlist's address must start with http:// or https://"));
            }
            let net = app.net.clone();
            let body = blocking(move || {
                net.get(&url, crate::tv::MAX_PLAYLIST_BYTES as u64).map_err(|e| match e {
                    NetError::NotFound => {
                        let what = "no playlist at this address (HTTP 404)";
                        ApiError::new(StatusCode::BAD_GATEWAY, "download_failed", what)
                    }
                    e => e.into(),
                })
            })
            .await?;
            String::from_utf8_lossy(&body).into_owned()
        }
        None => String::from_utf8_lossy(&b).into_owned(),
    };
    let stats = blocking(move || {
        let (entries, skipped) = crate::tv::parse_m3u(&text);
        if entries.is_empty() {
            return Err(ApiError::bad("no channels found (an M3U playlist with udp, rtp, rtsp or http(s) streams)"));
        }
        ch.import(&entries, skipped, q.mode).map_err(internal)
    })
    .await?;
    tracing::info!("TV: {} channels imported ({:?}), {} new", stats.channels, q.mode, stats.added);
    channels_changed(&app);
    Ok(Json(json!(stats)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelAdd {
    name: String,
    url: String,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    epg_id: Option<String>,
    /// List place (from 0); none: at the end.
    #[serde(default)]
    index: Option<usize>,
}

/// Add one channel (a stream address given by hand).
async fn channel_add(State(app): State<AppState>, _: Admin, Body(r): Body<ChannelAdd>) -> ApiResult {
    let ch = app.player.channels()?;
    let c = blocking(move || {
        let e = crate::tv::entry(&r.name, &r.url, r.logo.as_deref(), r.group.as_deref(), r.epg_id.as_deref())?;
        let id = ch.add(&e, r.index)?;
        ch.get(id).map_err(internal)
    })
    .await?;
    channels_changed(&app);
    Ok(Json(json!({"channel": c})))
}

/// Change a channel: name, stream address, logo, group, guide id, hidden.
async fn channel_put(
    State(app): State<AppState>,
    _: Admin,
    Path(id): Path<i64>,
    Body(r): Body<crate::tv::Edit>,
) -> ApiResult {
    let ch = app.player.channels()?;
    blocking(move || Ok(ch.edit(id, r)?)).await?;
    channels_changed(&app);
    ok()
}

async fn channel_delete(State(app): State<AppState>, _: Admin, Path(id): Path<i64>) -> ApiResult {
    let ch = app.player.channels()?;
    if !blocking(move || ch.remove(id).map_err(internal)).await? {
        return Err(ApiError::not_found());
    }
    channels_changed(&app);
    ok()
}

async fn channel_move(State(app): State<AppState>, _: Admin, Path(id): Path<i64>, Body(r): Body<MoveReq>) -> ApiResult {
    let ch = app.player.channels()?;
    blocking(move || Ok(ch.move_to(id, r.to)?)).await?;
    channels_changed(&app);
    ok()
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct TvPlayReq {
    /// A channel id; or its `number`; or a `step` up (1) or down (-1);
    /// or `previous`; none of them: the channel watched last.
    channel: Option<i64>,
    number: Option<u32>,
    step: Option<i32>,
    /// The channel watched before the one playing.
    previous: bool,
    force: bool,
}

async fn play(State(app): State<AppState>, Body(r): Body<TvPlayReq>) -> ApiResult {
    app.player.channels()?;
    let pick = match (r.channel, r.number, r.step, r.previous) {
        (Some(id), None, None, false) => Pick::Id(id),
        (None, Some(n), None, false) => Pick::Number(n),
        (None, None, Some(s), false) if s != 0 => Pick::Step(s.signum()),
        (None, None, None, true) => Pick::Previous,
        (None, None, None, false) => Pick::Last,
        _ => return Err(ApiError::bad("give one of channel, number, step or previous")),
    };
    app.player.tv_play(pick, r.force).await?;
    status_now(&app)
}

// ---- the TV guide ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideQ {
    channel: i64,
    /// Unix seconds; default: 3 hours ago to 8 days ahead.
    from: Option<i64>,
    to: Option<i64>,
}

async fn guide(State(app): State<AppState>, Query(q): Query<GuideQ>) -> ApiResult {
    let ch = app.player.channels()?;
    let guide = ch.guide.get();
    let at = crate::clock::now();
    let list = guide.programmes(q.channel, q.from.unwrap_or(at - 3 * 3600), q.to.unwrap_or(at + 8 * 86400));
    let small = app.guide_images.on(&ch);
    let list: Vec<Value> = list.iter().map(|p| programme(p, small)).collect();
    Ok(Json(json!({"channel": q.channel, "fetched": guide.fetched, "source": guide.source, "programmes": list})))
}

/// A programme for the apps: with small pictures switched on, also the id of
/// its small one ([`guide_image`]).
fn programme(p: &crate::tv_guide::Programme, small: bool) -> Value {
    let mut v = json!(p);
    if small && let Some(id) = p.image.as_deref().and_then(crate::guide_images::id) {
        v["small_image"] = id.into();
    }
    v
}

/// A small picture of the guide, fetched now if it is not ready.
async fn guide_image(
    State(app): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let ch = app.player.channels()?;
    if !app.guide_images.on(&ch) {
        return Err(ApiError::not_found());
    }
    let img = blocking(move || Ok(app.guide_images.get(&ch.guide.get(), &id)?)).await?;
    Ok(image_response(&headers, img.data, img.modified))
}

impl From<ImageError> for ApiError {
    fn from(e: ImageError) -> Self {
        match e {
            ImageError::NotFound => Self::not_found(),
            ImageError::Failed(e) => Self::new(StatusCode::BAD_GATEWAY, "download_failed", e),
        }
    }
}

/// Longest stretch of [`guide_day`].
const MAX_DAY_S: i64 = 36 * 3600;
/// Characters of a description there.
const DAY_DESC: usize = 400;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideDayQ {
    /// Unix seconds; default: now to a day later.
    from: Option<i64>,
    to: Option<i64>,
}

/// The programmes of all visible channels side by side, for a guide like a
/// printed one. Descriptions are cut short; [`guide`] has them whole.
async fn guide_day(State(app): State<AppState>, Query(q): Query<GuideDayQ>) -> ApiResult {
    let ch = app.player.channels()?;
    let from = q.from.unwrap_or_else(crate::clock::now);
    let to = q.to.unwrap_or(from + 86400).clamp(from, from.saturating_add(MAX_DAY_S));
    let small = app.guide_images.on(&ch);
    blocking(move || {
        let guide = ch.guide.get();
        let list: Vec<Value> = visible(&ch)?
            .into_iter()
            .filter_map(|id| {
                let mut l = guide.programmes(id, from, to);
                for p in &mut l {
                    if let Some(d) = &mut p.desc {
                        shorten(d, DAY_DESC);
                    }
                }
                let l: Vec<Value> = l.iter().map(|p| programme(p, small)).collect();
                (!l.is_empty()).then(|| json!({"channel": id, "programmes": l}))
            })
            .collect();
        Ok(Json(json!({"fetched": guide.fetched, "from": from, "to": to, "until": guide.until(), "channels": list})))
    })
    .await
}

/// `s` cut at a word to `max` characters, with an ellipsis.
fn shorten(s: &mut String, max: usize) {
    if let Some((cut, _)) = s.char_indices().nth(max) {
        let end = s[..cut].rfind(char::is_whitespace).unwrap_or(cut);
        s.truncate(end);
        s.push('…');
    }
}

/// The channels that are not hidden, in list order.
fn visible(ch: &Channels) -> Result<Vec<i64>, ApiError> {
    Ok(ch.list().map_err(internal)?.into_iter().filter(|c| !c.hidden).map(|c| c.id).collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideSearchQ {
    q: String,
    limit: Option<usize>,
}

/// Programmes still to come (or on) by their words, on all visible
/// channels.
async fn guide_search(State(app): State<AppState>, Query(q): Query<GuideSearchQ>) -> ApiResult {
    let ch = app.player.channels()?;
    let small = app.guide_images.on(&ch);
    blocking(move || {
        let guide = ch.guide.get();
        let max = q.limit.unwrap_or(100).clamp(1, 500);
        let found = guide.search(&visible(&ch)?, &q.q, crate::clock::now(), max);
        let list: Vec<Value> = found
            .into_iter()
            .map(|h| {
                let mut v = programme(h.programme, small);
                v["channel"] = h.channel.into();
                if h.in_text {
                    v["in_text"] = true.into();
                }
                v
            })
            .collect();
        Ok(Json(json!({"fetched": guide.fetched, "programmes": list})))
    })
    .await
}

async fn guide_delete(State(app): State<AppState>, _: Admin) -> ApiResult {
    let ch = app.player.channels()?;
    blocking(move || ch.guide.clear().map_err(internal)).await?;
    channels_changed(&app);
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideMediathekQ {
    id: String,
}

/// A programme's video in the ARD Mediathek (its id from the guide) as an
/// online video, to play like a Mediathek search result.
async fn guide_mediathek(State(app): State<AppState>, Query(q): Query<GuideMediathekQ>) -> ApiResult {
    let online = app.player.online()?;
    if !crate::ard_guide::valid_id(&q.id) {
        return Err(ApiError::bad("not a Mediathek programme"));
    }
    let net = app.net.clone();
    let accessible = app.player.cfg_audio_description();
    let item = blocking(move || {
        crate::ard_guide::video(&net, &q.id, accessible).map_err(|e| match e {
            NetError::NotFound => ApiError::new(StatusCode::NOT_FOUND, "not_found", "no longer in the Mediathek"),
            e => e.into(),
        })
    })
    .await?;
    // The app starts it at once: better no start than a failing one.
    if let Some(m) = online.mediathek.clone() {
        let url = item.url.clone();
        if blocking(move || Ok(m.reach(&url))).await? == Some(Verdict::NotHere) {
            return Err(crate::online::OnlineError::NotHere.into());
        }
    }
    Ok(Json(json!(item)))
}

/// Where the guide comes from and how that went, and how many pictures are
/// still to be made ready (`images_left`).
fn guide_status(app: &AppState, ch: &Channels) -> Value {
    let mut v = crate::tv_guide_update::status(ch, app.net.enabled());
    v["images_left"] = if app.guide_images.on(ch) { app.guide_images.left() } else { 0 }.into();
    v
}

async fn guide_source(State(app): State<AppState>) -> ApiResult {
    let ch = app.player.channels()?;
    Ok(Json(guide_status(&app, &ch)))
}

/// Set the guide's address and schedule (`{"url", "auto", "every_hours",
/// "ard", "dvb", "small_images", "small_images_channels"}`, each optional).
async fn guide_source_put(
    State(app): State<AppState>,
    _: Admin,
    Body(c): Body<crate::tv_guide_update::Change>,
) -> ApiResult {
    let ch = app.player.channels()?;
    let old = ch.source.get().0;
    let src = old.changed(c).map_err(ApiError::bad)?;
    let small = src.small_images != old.small_images;
    let ahead = small || src.small_images_channels != old.small_images_channels;
    let c2 = ch.clone();
    blocking(move || c2.source.set(src).map_err(internal)).await?;
    if ahead {
        app.guide_images.wake.notify_one();
    }
    if small {
        // The programmes now name small pictures, or no longer do.
        channels_changed(&app);
    }
    app.player.emit(json!({"type": "tv_guide", "running": ch.source.running()}));
    Ok(Json(guide_status(&app, &ch)))
}

/// What the cable signal of a channel's transponder carries of the guide
/// (`prmpctl live-tv guide dvb CHANNEL`; up to about a minute and a
/// quarter): to see whether the box passes it on.
async fn guide_dvb_test(State(app): State<AppState>, _: Admin, Query(q): Query<DvbTestQ>) -> ApiResult {
    let ch = app.player.channels()?;
    let id = q.channel;
    let rec = app.player.videos().and_then(|v| v.recorder.clone());
    blocking(move || {
        let fail = |e: String| ApiError::new(StatusCode::BAD_GATEWAY, "dvb_failed", e);
        // Live TV does not matter here: whoever asks may want to see
        // whether it stands still meanwhile.
        if crate::dvb_guide::busy(rec, || false)().is_some() {
            return Err(ApiError::conflict("busy", "a recording runs or is due soon; try again after it"));
        }
        let all = ch.list().map_err(internal)?;
        let c = all
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such channel"))?;
        crate::dvb_guide::test(c, &all, &ch.tuner).map(Json).map_err(fail)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DvbTestQ {
    channel: i64,
}

/// Fetch the guide now; it goes on in the background (see the status's
/// `running` and `last`, and the `tv_guide` events).
async fn guide_update(State(app): State<AppState>, _: Admin) -> ApiResult {
    let ch = app.player.channels()?;
    let p = app.player.clone();
    let emit: crate::tv_guide_update::Emit = Arc::new(move |v| p.emit(v));
    crate::tv_guide_update::start(&ch, &app.net, &emit, &app.player.guide_busy())?;
    Ok(Json(guide_status(&app, &ch)))
}

impl From<StartError> for ApiError {
    fn from(e: StartError) -> Self {
        match e {
            StartError::NoSource => Self::conflict("no_source", e.to_string()),
            StartError::Busy => Self::conflict("busy", e.to_string()),
            StartError::Net(e) => e.into(),
        }
    }
}

/// The channels the guide describes (as read at its last update), each
/// with the player's channels it is paired with now: by their guide id,
/// else by name. To choose a guide channel for a channel.
async fn guide_channels(State(app): State<AppState>, _: Admin) -> ApiResult {
    let ch = app.player.channels()?;
    let list = {
        let ch = ch.clone();
        blocking(move || ch.list().map_err(internal)).await?
    };
    let guide = ch.guide.get();
    let paired = crate::xmltv::Matcher::new(&list).pair_all(&guide.guide_channels);
    let out: Vec<Value> = guide
        .guide_channels
        .iter()
        .map(|g| json!({"id": g.id, "names": g.names, "paired": paired.get(&g.id).cloned().unwrap_or_default()}))
        .collect();
    Ok(Json(json!({"channels": out, "fetched": guide.fetched, "source": guide.source})))
}

// ---- teletext ----

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TtxQ {
    /// The channel (default: the one playing).
    channel: Option<i64>,
    sub: Option<u16>,
}

/// A channel's teletext (started if need be): its source, state, the pages
/// there are.
async fn teletext(State(app): State<AppState>, Query(q): Query<TtxQ>) -> ApiResult {
    app.player.channels()?;
    Ok(Json(app.player.teletext_session(q.channel)?.json()))
}

/// A page: 25 rows of 40 cells (`text`, and per cell one hex digit each of
/// `fg`, `bg` and `flags`), its subpages and links; `found: false` while
/// it is looked for (the header row still comes).
async fn teletext_page(State(app): State<AppState>, Path(n): Path<u16>, Query(q): Query<TtxQ>) -> ApiResult {
    app.player.channels()?;
    let (s, view) = app.player.teletext_page(q.channel, n, q.sub).await?;
    let (state, message) = s.state();
    let mut v = view.json();
    v["channel"] = json!(s.channel);
    v["source"] = json!(s.source);
    v["state"] = json!(state);
    v["message"] = json!(message);
    Ok(Json(v))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TtxStepQ {
    channel: Option<i64>,
    from: u16,
    /// up or down.
    dir: String,
}

/// The page after or before `from` that there is (`page`: null if none).
async fn teletext_step(State(app): State<AppState>, Query(q): Query<TtxStepQ>) -> ApiResult {
    app.player.channels()?;
    let up = match q.dir.as_str() {
        "up" => true,
        "down" => false,
        _ => return Err(ApiError::bad("dir must be up or down")),
    };
    Ok(Json(json!({"page": app.player.teletext_step(q.channel, q.from, up).await?})))
}

// ---- recordings ----

/// The recordings (what is planned or runs first, then the newest first),
/// and the space they take.
async fn recordings(State(app): State<AppState>) -> ApiResult {
    let rec = app.player.recorder()?;
    let playing = app.player.videos().and_then(|v| v.active()).and_then(|a| a.recording);
    blocking(move || {
        let list = rec.list().map_err(internal)?;
        Ok(Json(json!({"recordings": list, "space": rec.space(), "playing": playing})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecAddReq {
    channel: i64,
    /// Unix seconds; the configured extra minutes are added.
    start: i64,
    stop: i64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    desc: Option<String>,
}

/// Plan a recording (or start one now: a start in the past).
async fn recording_add(State(app): State<AppState>, Body(r): Body<RecAddReq>) -> ApiResult {
    let rec = app.player.recorder()?;
    let added = blocking(move || {
        rec.add(r.channel, r.start, r.stop, r.title, r.desc).map_err(|e| ApiError::bad(e.to_string()))
    })
    .await?;
    Ok(Json(json!(added)))
}

/// End a running recording (it is kept), or cancel a planned one.
async fn recording_stop(State(app): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let rec = app.player.recorder()?;
    blocking(move || {
        rec.get(id).map_err(internal)?.ok_or_else(ApiError::not_found)?;
        rec.stop(id).map_err(internal)
    })
    .await?;
    ok()
}

/// Delete a recording and its file.
async fn recording_delete(State(app): State<AppState>, who: Caller, Path(id): Path<i64>) -> ApiResult {
    let rec = app.player.recorder()?;
    let r = rec.clone();
    let found = blocking(move || r.get(id).map_err(internal)).await?.ok_or_else(ApiError::not_found)?;
    if found.state == "recording" {
        return Err(ApiError::conflict("recording", "the recording is still running: stop it first"));
    }
    if app.player.videos().and_then(|v| v.active()).and_then(|a| a.recording) == Some(id) {
        app.player.stop(&who.to_string()).await;
    }
    match blocking(move || rec.delete(id).map_err(internal)).await? {
        true => ok(),
        false => Err(ApiError::not_found()),
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RecPlayReq {
    /// From where it was left (default) or from the start.
    resume: Option<bool>,
    force: bool,
}

async fn recording_play(State(app): State<AppState>, Path(id): Path<i64>, Body(r): Body<RecPlayReq>) -> ApiResult {
    app.player.recorder()?;
    app.player.recording_play(id, r.resume.unwrap_or(true), r.force).await?;
    status_now(&app)
}
