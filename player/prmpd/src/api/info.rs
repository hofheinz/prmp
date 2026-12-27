//! Information pages.

use super::*;
use crate::info::Info;
use prmp_info::page::{MAX_ITEMS, MAX_PAGES, Page, Spot, first_view, steps, views};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/info", get(settings).put(settings_put))
        .route("/info/views", get(page_views))
        .route("/info/image", get(page_image))
        .route("/info/places", get(places))
        .route("/info/leagues", get(leagues))
        .route("/info/leagues/{key}/teams", get(teams))
}

fn info_settings(info: &Info) -> Value {
    let s = info.settings();
    json!({
        "pages": s.pages,
        "close_after": s.close_after,
        "has_fuel_key": info.has_fuel_key(),
        "max_pages": MAX_PAGES,
        "max_items": MAX_ITEMS,
    })
}

/// The pages as they are set up; of the key for the fuel prices only
/// whether there is one.
async fn settings(State(app): State<AppState>) -> ApiResult {
    Ok(Json(info_settings(&*app.player.info()?)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InfoReq {
    pages: Option<Vec<Page>>,
    close_after: Option<u32>,
    /// Tankerkönig's key; "" removes it.
    fuel_key: Option<String>,
}

/// Change the pages; what is left out stays.
async fn settings_put(State(app): State<AppState>, _: Admin, Body(r): Body<InfoReq>) -> ApiResult {
    let info = app.player.info()?.clone();
    let i = info.clone();
    blocking(move || {
        let mut s = (*i.settings()).clone();
        s.pages = r.pages.unwrap_or(s.pages);
        s.close_after = r.close_after.unwrap_or(s.close_after);
        i.set(s, r.fuel_key.as_deref()).map_err(ApiError::bad)
    })
    .await?;
    app.player.emit(json!({"type": "info_pages"}));
    Ok(Json(info_settings(&info)))
}

/// Which part of the pages is asked for, for the app's own view of them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageQ {
    #[serde(default)]
    page: usize,
    item: Option<usize>,
    view: Option<usize>,
    #[serde(default)]
    step: usize,
    /// "de" or "en"; the TV's language if left out.
    lang: Option<String>,
    width: Option<u32>,
    /// Wait this long for data not known yet (ms, at most 15 s).
    wait: Option<u64>,
}

/// The pages, a place on them and the language that a request means.
type What = (Arc<crate::info::Settings>, Page, Spot, prmp_info::Lang);

fn what(app: &AppState, q: &PageQ) -> Result<What, ApiError> {
    let s = app.player.info()?.settings();
    let page = s.pages.get(q.page).ok_or_else(ApiError::not_found)?.clone();
    let mut spot = Spot::page(q.page, &s.pages);
    if let Some(i) = q.item {
        let item = page.items.get(i).ok_or_else(ApiError::not_found)?;
        (spot.open, spot.view) = (Some(i), first_view(item));
    }
    if spot.open.is_some() {
        spot.view = q.view.unwrap_or(spot.view);
        spot.step = q.step;
    }
    let lang = crate::player::info_ctl::info_lang(lang(app, q.lang.as_deref()));
    Ok((s, page, spot, lang))
}

/// How long the picture of a page waits for data by default (ms).
const INFO_WAIT: u64 = 8000;

/// What an app needs to move through a page by itself: where the items
/// are in its picture, and the views of the one in full.
async fn page_views(State(app): State<AppState>, Query(q): Query<PageQ>) -> ApiResult {
    let (_, page, spot, lang) = what(&app, &q)?;
    let wait = Duration::from_millis(q.wait.unwrap_or(INFO_WAIT).min(15_000));
    let data = app.player.info()?.data_soon(&page, &spot, wait).await;
    let tiles: Vec<_> = prmp_info::view::places(page.items.len())
        .iter()
        .map(|r| [r.x / 1920.0, r.y / 1080.0, r.w / 1920.0, r.h / 1080.0].map(|f| (f as f64 * 1e4).round() / 1e4))
        .collect();
    let of = spot.open.and_then(|i| Some((page.items.get(i)?, data.get(i)?)));
    let names = of.map(|(i, d)| views(i, d, lang)).unwrap_or_default();
    let steps: Vec<usize> = of.map(|(i, d)| (0..names.len()).map(|v| steps(i, d, v)).collect()).unwrap_or_default();
    Ok(Json(json!({"tiles": tiles, "item": spot.open, "view": spot.view, "views": names, "steps": steps})))
}

/// A page (or one item of it) as a PNG picture.
async fn page_image(State(app): State<AppState>, Query(q): Query<PageQ>) -> Result<Response, ApiError> {
    let (settings, page, mut spot, lang) = what(&app, &q)?;
    let wait = Duration::from_millis(q.wait.unwrap_or(INFO_WAIT).min(15_000));
    let data = app.player.info()?.data_soon(&page, &spot, wait).await;
    let width = q.width.unwrap_or(1920).clamp(320, 3840);
    let png = blocking(move || {
        spot.settle(&settings.pages, &data, lang);
        let to = prmp_info::view::Target { width, height: width * 9 / 16, over: false, keys: false };
        Ok(crate::player::info_ctl::draw(&settings.pages, &spot, &data, lang, to).still().png())
    })
    .await?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlacesQ {
    q: String,
    lang: Option<String>,
}

/// Places by name or postal code, for the pages' settings.
async fn places(State(app): State<AppState>, Query(q): Query<PlacesQ>) -> ApiResult {
    let info = app.player.info()?.clone();
    let lang = lang(&app, q.lang.as_deref());
    let places = blocking(move || Ok(info.places(&q.q, lang)?)).await?;
    Ok(Json(json!({"places": places})))
}

/// The football leagues there are.
async fn leagues(State(app): State<AppState>) -> ApiResult {
    let info = app.player.info()?.clone();
    let leagues = blocking(move || Ok(info.known_leagues()?)).await?;
    Ok(Json(json!({"leagues": *leagues})))
}

/// The teams of a football league, by name.
async fn teams(State(app): State<AppState>, Path(key): Path<String>) -> ApiResult {
    let info = app.player.info()?.clone();
    let teams = blocking(move || Ok(info.teams(&key)?)).await?;
    Ok(Json(json!({"teams": teams.ok_or_else(ApiError::not_found)?})))
}
