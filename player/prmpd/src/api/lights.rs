//! Lights.

use super::*;
use crate::lights::{LightsCtl, LightsError, PaletteReq, RoutineReq, Stored};
use prmp_lights::{RequestError, Speed, TestKind};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/lights", get(overview).put(music_put))
        .route("/lights/control", post(control))
        .route("/lights/identify", post(identify))
        .route("/lights/permit-join", post(permit_join))
        .route("/lights/devices/{ieee}", put(device_put).delete(device_delete))
        .route("/lights/devices/{ieee}/bind", post(device_bind))
        .route("/lights/groups", post(group_add))
        .route("/lights/groups/{id}", put(group_put).delete(group_delete))
        .route("/lights/groups/{id}/scenes", post(scene_add))
        .route("/lights/groups/{id}/scenes/{scene}", put(scene_put).delete(scene_delete))
        .route("/lights/groups/{id}/scenes/{scene}/recall", post(scene_recall))
        .route("/lights/groups/{id}/next-scene", post(scene_step))
        .route("/lights/groups/{id}/atmosphere", post(atmosphere_start).delete(atmosphere_stop))
        .route("/lights/groups/{id}/shortcuts", put(shortcuts_put))
        .route("/lights/atmospheres", get(atmospheres))
        .route("/lights/palettes", post(palette_add))
        .route("/lights/palettes/restore", post(palettes_restore))
        .route("/lights/palettes/{id}", put(palette_put).delete(palette_delete))
        .route("/lights/palettes/{id}/restore", post(palette_restore))
        .route("/lights/routines", get(routines).post(routine_add))
        .route("/lights/routines/{id}", put(routine_put).delete(routine_delete))
        .route("/lights/routines/{id}/start", post(routine_start))
        .route("/lights/routines/{id}/stop", post(routine_stop))
        .route("/lights/routines/{id}/skip", post(routine_skip))
        .route("/lights/test", post(test))
        .route("/lights/diagnostics", get(diagnostics))
        .route("/lights/diagnostics/reset", post(diagnostics_reset))
        .route("/lights/debug", post(debug))
}

/// What most changes answer: the lights as `GET /lights` has them.
fn all(l: &LightsCtl) -> ApiResult {
    Ok(Json(l.json()))
}

/// The same with the id of what was made, as `what`.
fn all_with(l: &LightsCtl, what: &str, id: impl Into<Value>) -> ApiResult {
    let mut v = l.json();
    v[what] = id.into();
    Ok(Json(v))
}

async fn overview(State(app): State<AppState>) -> ApiResult {
    all(&*app.player.lights_or()?)
}

/// How the lights follow the music.
#[derive(Deserialize)]
struct MusicReq {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    room: Option<u32>,
    #[serde(flatten)]
    settings: prmp_lights::Settings,
    #[serde(flatten)]
    _more: NoMore,
}

async fn music_put(State(app): State<AppState>, Body(r): Body<MusicReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.update(Stored { enabled: r.enabled, room: r.room, settings: r.settings }).map_err(internal)?;
    app.player.emit(json!({"type": "lights"}));
    all(&l)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdentifyReq {
    lights: Vec<String>,
}

async fn identify(State(app): State<AppState>, Body(r): Body<IdentifyReq>) -> ApiResult {
    if r.lights.is_empty() || r.lights.len() > 32 {
        return Err(ApiError::bad("name 1 to 32 lights"));
    }
    app.player.lights_or()?.lights.identify(r.lights);
    ok()
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum TestReqKind {
    Sync,
    Rate,
    Stop,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TestReq {
    kind: TestReqKind,
    #[serde(default)]
    force: bool,
}

async fn test(State(app): State<AppState>, Body(r): Body<TestReq>) -> ApiResult {
    let kind = match r.kind {
        TestReqKind::Sync => Some(TestKind::Sync),
        TestReqKind::Rate => Some(TestKind::Rate),
        TestReqKind::Stop => None,
    };
    let l = app.player.lights_or()?.clone();
    app.player.lights_test(kind, r.force).await?;
    Ok(Json(l.diagnostics()))
}

async fn diagnostics(State(app): State<AppState>) -> ApiResult {
    Ok(Json(app.player.lights_or()?.diagnostics()))
}

async fn diagnostics_reset(State(app): State<AppState>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.reset_diagnostics();
    Ok(Json(l.diagnostics()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DebugReq {
    on: bool,
}

async fn debug(State(app): State<AppState>, Body(r): Body<DebugReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.set_debug(r.on);
    Ok(Json(l.diagnostics()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PermitJoinReq {
    seconds: u32,
}

impl From<LightsError> for ApiError {
    fn from(e: LightsError) -> Self {
        use LightsError as E;
        use RequestError as R;
        let m = e.to_string();
        match e {
            E::NotFound(_) => ApiError::new(StatusCode::NOT_FOUND, "not_found", m),
            E::Bad(_) => ApiError::bad(m),
            E::Z2m(R::NotConnected) => ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "zigbee_unreachable", m),
            E::Z2m(R::Timeout) => ApiError::new(StatusCode::GATEWAY_TIMEOUT, "zigbee_timeout", m),
            E::Z2m(R::Failed(_)) => ApiError::new(StatusCode::BAD_GATEWAY, "zigbee_error", m),
            E::Io(_) => ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", m),
        }
    }
}

/// Let new devices join the Zigbee network (admin devices only).
async fn permit_join(State(app): State<AppState>, _: Admin, Body(r): Body<PermitJoinReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.permit_join(r.seconds).await?;
    all(&l)
}

#[derive(Deserialize)]
struct ControlReq {
    target: String,
    #[serde(flatten)]
    state: serde_json::Map<String, Value>,
}

/// Switch, dim or colour a light or a group.
async fn control(State(app): State<AppState>, Body(r): Body<ControlReq>) -> ApiResult {
    app.player.lights_or()?.control(&r.target, &Value::Object(r.state))?;
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceReq {
    /// Rename it.
    name: Option<String>,
    /// Move it into a room (a group's id) or out of its room (null).
    #[serde(default, deserialize_with = "crate::util::present")]
    room: Option<Option<u32>>,
}

async fn device_put(
    State(app): State<AppState>,
    _: Admin,
    Path(ieee): Path<String>,
    Body(r): Body<DeviceReq>,
) -> ApiResult {
    let l = app.player.lights_or()?;
    if let Some(n) = &r.name {
        l.rename_device(&ieee, n).await?;
    }
    let bound = match r.room {
        Some(room) => l.set_device_room(&ieee, room).await?,
        None => json!({}),
    };
    all_with(&l, "bind_error", bound["bind_error"].clone())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForceQ {
    #[serde(default)]
    force: bool,
}

async fn device_delete(
    State(app): State<AppState>,
    _: Admin,
    Path(ieee): Path<String>,
    Query(q): Query<ForceQ>,
) -> ApiResult {
    let l = app.player.lights_or()?;
    l.remove_device(&ieee, q.force).await?;
    all(&l)
}

async fn device_bind(State(app): State<AppState>, _: Admin, Path(ieee): Path<String>) -> ApiResult {
    app.player.lights_or()?.bind_remote(&ieee).await?;
    ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupReq {
    name: Option<String>,
    members: Option<Vec<String>>,
    room: Option<bool>,
}

async fn group_add(State(app): State<AppState>, _: Admin, Body(r): Body<GroupReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    let id = l.create_group(r.name.as_deref().unwrap_or(""), r.room.unwrap_or(false)).await?;
    if let Some(m) = &r.members {
        l.update_group(id, None, Some(m), None).await?;
    }
    all_with(&l, "group", id)
}

async fn group_put(State(app): State<AppState>, _: Admin, Path(id): Path<u32>, Body(r): Body<GroupReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.update_group(id, r.name.as_deref(), r.members.as_deref(), r.room).await?;
    all(&l)
}

async fn group_delete(State(app): State<AppState>, _: Admin, Path(id): Path<u32>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.delete_group(id).await?;
    all(&l)
}

/// A new scene: always the lights' state now.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneAddReq {
    name: Option<String>,
}

/// A change to a scene.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneReq {
    name: Option<String>,
    /// Store the lights' current state in the scene.
    #[serde(default)]
    capture: bool,
}

async fn scene_add(State(app): State<AppState>, Path(id): Path<u32>, Body(r): Body<SceneAddReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    let sid = l.save_scene(id, r.name.as_deref().unwrap_or("")).await?;
    all_with(&l, "scene", sid)
}

async fn scene_put(
    State(app): State<AppState>,
    Path((id, sid)): Path<(u32, u32)>,
    Body(r): Body<SceneReq>,
) -> ApiResult {
    let l = app.player.lights_or()?;
    l.update_scene(id, sid, r.name.as_deref(), r.capture).await?;
    all(&l)
}

async fn scene_delete(State(app): State<AppState>, Path((id, sid)): Path<(u32, u32)>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.delete_scene(id, sid).await?;
    all(&l)
}

async fn scene_recall(State(app): State<AppState>, Path((id, sid)): Path<(u32, u32)>) -> ApiResult {
    app.player.lights_or()?.recall_scene(id, sid)?;
    ok()
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SceneStepReq {
    /// 1: the next scene (default), −1: the one before.
    step: Option<i32>,
}

/// The next (or previous) scene of a group, as a remote's arrows do.
async fn scene_step(State(app): State<AppState>, Path(id): Path<u32>, Body(r): Body<SceneStepReq>) -> ApiResult {
    let step = if r.step.unwrap_or(1) < 0 { -1 } else { 1 };
    let l = app.player.lights_or()?;
    let sid = l.step_scene(id, step)?;
    all_with(&l, "scene", sid)
}

async fn atmospheres(State(app): State<AppState>) -> ApiResult {
    Ok(Json(app.player.lights_or()?.atmospheres_json()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AtmosphereReq {
    palette: String,
    speed: Option<Speed>,
    brightness: Option<u8>,
    depth: Option<f64>,
}

/// Start (or change) a room's atmosphere.
async fn atmosphere_start(State(app): State<AppState>, Path(id): Path<u32>, Body(r): Body<AtmosphereReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.start_atmosphere(id, &r.palette, r.speed, r.brightness, r.depth)?;
    all(&l)
}

async fn atmosphere_stop(State(app): State<AppState>, Path(id): Path<u32>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.stop_atmosphere(id);
    all(&l)
}

/// The routines alone (prmpctl), with the rooms and scenes to name them.
async fn routines(State(app): State<AppState>) -> ApiResult {
    let l = app.player.lights_or()?;
    let v = l.json();
    Ok(Json(json!({
        "routines": v["routines"],
        "clock": v["clock"],
        "rooms": v["groups"].as_array().map(|g| g.iter().filter(|g| g["room"] == true)
            .map(|g| json!({"id": g["id"], "name": g["name"], "scenes": g["scenes"]})).collect::<Vec<_>>()),
    })))
}

async fn routine_add(State(app): State<AppState>, Body(r): Body<RoutineReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    let id = l.add_routine(r)?;
    all_with(&l, "routine", id)
}

async fn routine_put(State(app): State<AppState>, Path(id): Path<u32>, Body(r): Body<RoutineReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.update_routine(id, r)?;
    all(&l)
}

async fn routine_delete(State(app): State<AppState>, Path(id): Path<u32>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.delete_routine(id)?;
    all(&l)
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RoutineStartReq {
    /// A short try (a fade in 30 s); the lights are put back after it.
    #[serde(rename = "try", default)]
    try_it: bool,
}

async fn routine_start(State(app): State<AppState>, Path(id): Path<u32>, Body(r): Body<RoutineStartReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.start_routine(id, r.try_it)?;
    all(&l)
}

async fn routine_stop(State(app): State<AppState>, Path(id): Path<u32>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.stop_routine(id);
    all(&l)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoutineSkipReq {
    /// Skip the next run (false: run it after all).
    skip: bool,
}

async fn routine_skip(State(app): State<AppState>, Path(id): Path<u32>, Body(r): Body<RoutineSkipReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.skip_routine(id, r.skip)?;
    all(&l)
}

async fn palette_add(State(app): State<AppState>, Body(r): Body<PaletteReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    let id = l.add_palette(&r)?;
    all_with(&l, "palette", id)
}

async fn palette_put(State(app): State<AppState>, Path(id): Path<String>, Body(r): Body<PaletteReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.update_palette(&id, &r)?;
    all(&l)
}

async fn palette_delete(State(app): State<AppState>, Path(id): Path<String>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.delete_palette(&id)?;
    all(&l)
}

/// Bring back all built-in palettes: deleted ones return, changed ones are reset.
async fn palettes_restore(State(app): State<AppState>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.restore_palettes(None)?;
    all(&l)
}

/// Reset one built-in palette (or bring it back).
async fn palette_restore(State(app): State<AppState>, Path(id): Path<String>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.restore_palettes(Some(&id))?;
    all(&l)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShortcutsReq {
    /// Palette IDs, in order.
    palettes: Vec<String>,
}

/// The palettes a room shows as shortcuts on the rooms overview.
async fn shortcuts_put(State(app): State<AppState>, Path(id): Path<u32>, Body(r): Body<ShortcutsReq>) -> ApiResult {
    let l = app.player.lights_or()?;
    l.set_shortcuts(id, &r.palettes)?;
    all(&l)
}
