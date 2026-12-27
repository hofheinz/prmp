//! What the actions of [`crate::actions`] do (0.7.3; with values, and for
//! more than what plays, 0.8.47): a key assigned to one, `prmpctl do` and
//! `POST /keys/do` all end in [`Player::remote_do`]. Also the things an
//! action can be given by name ([`Player::choices`]), switching the TV on
//! and off, and the picture settings of the video playing.

use super::*;
use crate::actions::{Action, Choice, Do};
use crate::screen_guide::Lang;
use crate::video::card::{Card, Icon};

/// What the 5.1 upmix's presets are called: name, English, German.
const PRESET_NAMES: &[(&str, &str, &str)] = &[
    ("natural", "Natural", "Natürlich"),
    ("direct", "Direct (no upmix)", "Direkt (ohne Upmix)"),
    ("small_room", "Small room", "Kleiner Raum"),
    ("wide", "Wide stage", "Breite Bühne"),
    ("hall", "Concert hall", "Konzertsaal"),
    ("cathedral", "Cathedral", "Kathedrale"),
    ("vocal", "Vocal", "Gesang"),
    ("all_channel", "All speakers", "Alle Lautsprecher"),
    ("night", "Night", "Nacht"),
];

/// A programme is recorded this long if the guide does not say when it
/// ends.
const RECORD_S: i64 = 3600;

/// Something an action can be given: what it is, how it is written, and
/// how it is called in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct Named<T> {
    pub is: T,
    pub name: String,
    pub value: String,
    pub text: String,
}

/// Things by their names, or (`numbers`) also by their numbers in the list.
struct Names<T> {
    all: Vec<Named<T>>,
    numbers: Vec<u32>,
}

impl<T: Clone> Names<T> {
    /// By name only.
    fn plain(it: impl IntoIterator<Item = (T, String)>) -> Names<T> {
        let all = it.into_iter().map(|(is, n)| Named { is, name: n.clone(), value: n.clone(), text: n }).collect();
        Names { all, numbers: vec![] }
    }

    /// By name or number; a name that is there twice is written as its
    /// number.
    fn numbered(it: impl IntoIterator<Item = (T, u32, String)>) -> Names<T> {
        let list: Vec<(T, u32, String)> = it.into_iter().collect();
        let once = |n: &str| list.iter().filter(|x| same(&x.2, n)).count() == 1 && n.parse::<u32>().is_err();
        let all = list
            .iter()
            .map(|(is, i, n)| Named {
                is: is.clone(),
                name: n.clone(),
                value: if once(n) { n.clone() } else { i.to_string() },
                text: format!("{i}  {n}"),
            })
            .collect();
        Names { all, numbers: list.iter().map(|x| x.1).collect() }
    }

    fn find(&self, value: &str) -> Result<T, PlayerError> {
        let n = value.parse::<u32>().ok();
        let by_number = || self.numbers.iter().position(|i| Some(*i) == n);
        let by_name = || self.all.iter().position(|x| same(&x.name, value));
        let i = self.all.iter().position(|x| same(&x.value, value)).or_else(by_number).or_else(by_name);
        i.map(|i| self.all[i].is.clone()).ok_or(PlayerError::NoSuchItem)
    }
}

/// "Information page 2: Weather".
fn info_text(a: &Action, number: u32, name: &str, lang: Lang) -> String {
    let page = a.with[usize::from(lang == Lang::De)].replace("{}", &number.to_string());
    if name.trim().is_empty() { page } else { format!("{page}: {}", name.trim()) }
}

/// The same name, whatever the case.
fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn no_video() -> PlayerError {
    PlayerError::BadRequest("no video is playing".into())
}

fn off(what: &str) -> PlayerError {
    PlayerError::BadRequest(format!("{what} switched off"))
}

fn light_error(e: crate::lights::LightsError) -> PlayerError {
    match e {
        crate::lights::LightsError::NotFound(_) => PlayerError::NoSuchItem,
        e => PlayerError::BadRequest(e.to_string()),
    }
}

impl Player {
    /// Audio description preferred (`[mpv] audio_description`).
    pub fn cfg_audio_description(&self) -> bool {
        self.cfg.mpv.audio_description
    }

    /// The TV's remote is listened to (`[cec] remote_keys`).
    pub fn takes_tv_keys(&self) -> bool {
        self.cfg.cec.enabled && self.cfg.cec.remote_keys
    }

    /// Remote keys reach the player: the TV's or a remote control's of its
    /// own (`[input]`).
    pub fn cfg_remote_keys(&self) -> bool {
        self.takes_tv_keys() || self.cfg.input.enabled
    }

    /// The language of what is shown on the TV.
    pub fn words_lang(&self) -> Lang {
        self.guide_lang()
    }

    /// The music library is on (`[music] enabled`).
    pub fn music_enabled(&self) -> bool {
        self.cfg.music.enabled
    }

    /// Jump `ms` forward (negative: back) in the video, else in the music
    /// (the radio has nowhere to jump).
    async fn remote_seek(self: &Arc<Self>, video: Option<&crate::video::Active>, ms: i64) -> Result<(), PlayerError> {
        if let Some(a) = video {
            self.video_skip(a, ms).await;
            return Ok(());
        }
        let st = self.state.lock().unwrap().clone();
        if st.current.is_none() || self.radio_session().is_some() {
            return Ok(());
        }
        let now = match (st.status, self.engine.position()) {
            (Status::Playing, Some((_, ms))) => ms,
            _ => st.position_ms,
        };
        self.seek(now.saturating_add_signed(ms)).await
    }

    /// Do an action, as a key assigned to it does.
    pub async fn remote_do(self: &Arc<Self>, d: &Do) -> Result<(), PlayerError> {
        let video = self.active_video();
        let w = self.guide_lang().words();
        let value = d.value.as_deref();
        let number = d.number().unwrap_or_default();
        match d.action.name {
            "none" | "usual" => Ok(()),
            // Only from an app or `prmpctl`: keys are followed before.
            "key" => {
                let slot = crate::keys::Slot { key: d.key().ok_or(PlayerError::NoSuchItem)?, long: false };
                let from = Some("another key".to_string());
                self.key_press_later(crate::keys::Press { slot, from, again: false }).await;
                Ok(())
            }
            // ---- playback ----
            "play_pause" => self.toggle(true).await,
            "play" => self.play(None, true).await,
            "pause" => {
                self.pause().await;
                Ok(())
            }
            "stop" => {
                self.stop("the action \"stop\"").await;
                Ok(())
            }
            "next" => self.next().await,
            "previous" => self.previous().await,
            "restart" => self.seek(0).await,
            "seek_back" => self.remote_seek(video.as_ref(), -number * 1000).await,
            "seek_forward" => self.remote_seek(video.as_ref(), number * 1000).await,
            "shuffle" => {
                let on = !self.state.lock().unwrap().shuffle;
                self.set_options(Options { shuffle: Some(on), ..Default::default() }).await?;
                self.said(w.shuffle, if on { w.on } else { w.off }).await
            }
            "repeat" => {
                let (next, text) = match self.state.lock().unwrap().repeat {
                    Repeat::Off => (Repeat::All, w.repeat_all),
                    Repeat::All => (Repeat::One, w.repeat_one),
                    Repeat::One => (Repeat::Off, w.off),
                };
                self.set_options(Options { repeat: Some(next), ..Default::default() }).await?;
                self.said(w.repeat, text).await
            }
            // ---- sound ----
            "volume_up" => self.volume("up", None).await,
            "volume_down" => self.volume("down", None).await,
            "mute" => self.volume("mute", None).await,
            "volume" => self.volume(&number.to_string(), None).await,
            "audio_track" => self.next_track("audio").await,
            "audio_later" | "audio_earlier" => {
                let now = video.ok_or_else(no_video)?.mpv.view().audio_delay_ms;
                let step = if d.action.name == "audio_later" { number } else { -number };
                self.video_audio_delay((now + step).clamp(-5000, 5000)).await
            }
            "surround" => {
                let on = self.state.lock().unwrap().layout != "5.1";
                let layout = Some(if on { "5.1" } else { "stereo" }.to_string());
                self.set_options(Options { layout, ..Default::default() }).await?;
                self.said(w.surround, if on { w.on } else { w.off }).await
            }
            "surround_next" => {
                let now = self.state.lock().unwrap().upmix.clone();
                let i = PRESET_NAMES.iter().position(|p| p.0 == now).map_or(0, |i| (i + 1) % PRESET_NAMES.len());
                let (name, en, de) = PRESET_NAMES[i];
                self.set_options(Options { upmix: Some(name.into()), ..Default::default() }).await?;
                self.said(w.surround_preset, if self.guide_lang() == Lang::De { de } else { en }).await
            }
            // ---- live TV and radio ----
            "live_tv" => self.tv_play(tv_ctl::Pick::Last, true).await,
            "channel" => {
                let id = self.channel_names()?.find(value.unwrap_or_default())?;
                self.tv_play(tv_ctl::Pick::Id(id), true).await
            }
            "channel_up" | "channel_down" => {
                let step = if d.action.name == "channel_up" { 1 } else { -1 };
                if video.is_none() && self.radio_session().is_some() {
                    self.radio_play(radio_ctl::RadioPick::Step(step), true).await
                } else {
                    self.tv_step(step).await
                }
            }
            "channel_previous" => self.tv_play(tv_ctl::Pick::Previous, true).await,
            "live" => match video.and_then(|a| a.channel) {
                Some(c) => self.tv_play(tv_ctl::Pick::Id(c.id), true).await,
                None => Err(PlayerError::BadRequest("no channel is on".into())),
            },
            // In a guide on the TV: the programme highlighted there.
            "record" if self.guide_page_open() => self.guide_page_key(crate::screen_guide::Key::Record).await,
            "record" if self.screen_guide_open() => {
                self.screen_guide_key(crate::screen_guide::Key::Record).await.map(|_| ())
            }
            "record" => self.record_toggle().await,
            "guide" => self.screen_guide_toggle().await,
            "guide_page" => self.guide_page_toggle().await,
            "teletext" => match value.and_then(|v| v.parse().ok()) {
                Some(page) if self.teletext_page_shown() != Some(page) => {
                    self.teletext_show(Some(page), None, None).await
                }
                _ => self.teletext_toggle().await,
            },
            "radio" => self.radio_play(radio_ctl::RadioPick::Last, true).await,
            "station" => {
                let id = self.station_names()?.find(value.unwrap_or_default())?;
                self.radio_play(radio_ctl::RadioPick::Favorite(id), true).await
            }
            // ---- music, web, information pages ----
            "music" => self.play_music(true).await,
            "playlist" => {
                let id = self.playlist_names()?.find(value.unwrap_or_default())?;
                let me = self.clone();
                let tracks = tokio::task::spawn_blocking(move || -> Result<Vec<i64>, crate::playlists::PlError> {
                    Ok(me.db.playlist_entries(id)?.iter().filter_map(|e| e.resolve(&me.lib)).collect())
                });
                let bad = |e: String| PlayerError::BadRequest(e);
                let tracks = tracks.await.map_err(|e| bad(e.to_string()))?.map_err(|e| bad(e.to_string()))?;
                self.queue_add(tracks, AddMode::Replace, true, true).await.map(|_| ())
            }
            "online_playlist" => {
                let id = self.online_names()?.find(value.unwrap_or_default())?;
                let online = self.online().ok_or_else(|| off("online videos are"))?;
                let found = online.store.playlist(id).map_err(|e| PlayerError::Video(e.to_string()))?;
                let (info, items) = found.ok_or(PlayerError::NoSuchItem)?;
                let items: Vec<_> = items.into_iter().filter_map(crate::online::Item::clean).collect();
                let now = online_ctl::OnlineNow {
                    items: Arc::new(items),
                    index: 0,
                    name: Some(info.name),
                    playlist: Some(id),
                    is_playlist: true,
                };
                self.online_play(now, true, true).await
            }
            "web" => match value {
                None => self.web_play(web_ctl::WebPick::Last, true).await,
                Some(v) => {
                    let id = self.page_names()?.find(v)?;
                    self.web_play(web_ctl::WebPick::Bookmark(id), true).await
                }
            },
            "info_page" => {
                let page = value.map(|v| self.info_names()?.find(v)).transpose()?.unwrap_or(0);
                self.info_toggle(page).await
            }
            // ---- picture and display ----
            "whats_on" => self.show_whats_on().await,
            "picture" => {
                let off = self.videos.as_ref().is_some_and(|v| v.picture_off.load(std::sync::atomic::Ordering::SeqCst));
                self.video_picture(off).await
            }
            "subtitles" => self.next_track("sub").await,
            "deinterlace" | "aspect" | "zoom" | "quality" => self.video_view(d.action.name, "cycle").await,
            "statistics" => {
                let a = video.ok_or_else(no_video)?;
                a.mpv.toggle_info().await.map_err(|e| PlayerError::Video(e.to_string()))?;
                self.emit_status();
                Ok(())
            }
            // ---- lights ----
            "lights" | "lights_on" | "lights_off" | "lights_brighter" | "lights_dimmer" => {
                let l = self.lights_or()?;
                let rooms = self.light_rooms(value)?;
                let button = match d.action.name {
                    "lights" if rooms.iter().any(|r| l.any_on(*r)) => "off",
                    "lights" | "lights_on" => "on",
                    "lights_off" => "off",
                    "lights_brighter" => "brightness_up_click",
                    _ => "brightness_down_click",
                };
                for r in rooms {
                    l.press(r, button).map_err(light_error)?;
                }
                Ok(())
            }
            "scene" => {
                let l = self.lights_or()?;
                let names = Names::plain(scenes(l));
                let v = value.unwrap_or_default();
                // The scene's name alone, if only one room has it.
                let of = names.all.iter().filter(|n| n.value.split_once('/').is_some_and(|(_, s)| same(s, v)));
                let alone: Vec<_> = of.map(|n| n.is).collect();
                let (room, id) =
                    names.find(v).or(if let [one] = alone[..] { Ok(one) } else { Err(PlayerError::NoSuchItem) })?;
                l.recall_scene(room, id).map_err(light_error)
            }
            "scene_next" => {
                let l = self.lights_or()?;
                for r in self.light_rooms(value)? {
                    l.step_scene(r, 1).map_err(light_error)?;
                }
                Ok(())
            }
            "atmosphere" => {
                let l = self.lights_or()?;
                let (room, palette) = Names::plain(atmospheres(l)).find(value.unwrap_or_default())?;
                let runs = l.setup().meta(room).atmosphere.is_some_and(|a| a.palette == palette);
                if runs {
                    l.stop_atmosphere(room);
                    return Ok(());
                }
                l.start_atmosphere(room, &palette, None, None, None).map_err(light_error)
            }
            "music_lights" => {
                let l = self.lights_or()?;
                let st = l.stored();
                l.update(crate::lights::Stored { enabled: !st.enabled, ..st })
                    .map_err(|e| PlayerError::BadRequest(e.to_string()))?;
                self.emit(json!({"type": "lights"}));
                Ok(())
            }
            "routine" => {
                let l = self.lights_or()?;
                let id = Names::plain(routines(l)).find(value.unwrap_or_default())?;
                if l.stop_routine(id) { Ok(()) } else { l.start_routine(id, false).map_err(light_error) }
            }
            // ---- the TV ----
            "tv_power" => self.tv_power(None).await,
            "tv_on" => self.tv_power(Some(true)).await,
            "tv_off" => self.tv_power(Some(false)).await,
            a => Err(PlayerError::BadRequest(format!("no action {a}"))),
        }
    }

    /// Show on the TV what an action changed.
    async fn said(self: &Arc<Self>, heading: &str, text: &str) -> Result<(), PlayerError> {
        self.show_notice(&Card::notice(heading, text), keys_ctl::NOTICE_MS);
        Ok(())
    }

    /// The video's next subtitle (`sub`) or audio (`audio`) track.
    pub(super) async fn next_track(&self, what: &str) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(no_video)?;
        a.mpv.command(json!(["no-osd", "cycle", what])).await.map_err(|e| PlayerError::Video(e.to_string()))?;
        a.mpv.show_track(what).await;
        if what == "audio" {
            a.mpv.reopen_audio_soon();
        }
        Ok(())
    }

    /// What is on, shown on the TV: the channel and its programme, the
    /// position in the video, the radio station or the track.
    async fn show_whats_on(self: &Arc<Self>) -> Result<(), PlayerError> {
        if self.tv_banner_again().await {
            return Ok(());
        }
        if let Some(a) = self.active_video() {
            a.mpv.show_progress().await;
            return Ok(());
        }
        let some = |s: &Value| s.as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let st = self.status();
        let mut card = Card { icon: Icon::Play, ..Default::default() };
        if st["radio"].is_object() {
            card.title = some(&st["radio"]["station"]["name"]).unwrap_or_default();
            card.detail = some(&st["radio"]["title"]);
        } else if st["web"].is_object() {
            card.title = some(&st["web"]["title"]).or_else(|| some(&st["web"]["name"])).unwrap_or_default();
        } else if let Some(t) = some(&st["current"]["track"]["title"]).filter(|_| st["state"] != "stopped") {
            card.title = t;
            card.detail = some(&st["current"]["track"]["artist"]);
            if st["state"] == "paused" {
                (card.icon, card.kicker) = (Icon::Pause, Some(self.guide_lang().words().paused.into()));
            }
        } else {
            (card.icon, card.title) = (Icon::None, self.guide_lang().words().nothing_on.into());
        }
        self.show_notice(&card, 4000);
        Ok(())
    }

    /// Record what is on, to the programme's end (an hour without a
    /// guide), or end the recording of this channel that runs.
    pub(super) async fn record_toggle(self: &Arc<Self>) -> Result<(), PlayerError> {
        let rec = self.videos.as_ref().and_then(|v| v.recorder.clone()).ok_or_else(|| off("recording is"))?;
        let c = self.active_video().and_then(|a| a.channel);
        let c = c.ok_or_else(|| PlayerError::BadRequest("no channel is on".into()))?;
        let err = |e: anyhow::Error| PlayerError::BadRequest(e.to_string());
        let lang = self.guide_lang();
        let w = lang.words();
        let runs = rec.list().map_err(err)?.into_iter().find(|r| r.channel_id == c.id && r.state == "recording");
        if let Some(r) = runs {
            rec.stop(r.id).map_err(err)?;
            let card = Card {
                kicker: Some(w.recording.into()),
                title: r.title,
                detail: Some(w.recording_ends.into()),
                ..Default::default()
            };
            self.show_notice(&card, keys_ctl::NOTICE_MS);
            return Ok(());
        }
        let now = crate::tv_guide::now();
        let on = self.channels()?.guide.get().upcoming(c.id, now, 1).into_iter().find(|p| p.start <= now);
        let (start, stop, title, desc) = match on {
            Some(p) => (p.start, p.stop, Some(p.title), p.desc),
            None => (now, now + RECORD_S, None, None),
        };
        let r = rec.add(c.id, start, stop, title, desc).map_err(err)?;
        self.record_watch(&rec, r.id, r.title.clone());
        let until = format!("{} {}", w.recording_until, crate::screen_guide::local_hm(stop));
        let card = Card { kicker: Some(w.recording.into()), title: r.title, detail: Some(until), ..Default::default() };
        self.show_notice(&card, keys_ctl::NOTICE_MS);
        Ok(())
    }

    // ---- what actions can be given ----

    fn channel_names(&self) -> Result<Names<i64>, PlayerError> {
        let all = self.channels()?.list().map_err(|e| PlayerError::Video(e.to_string()))?;
        Ok(Names::numbered(all.into_iter().filter(|c| c.number > 0).map(|c| (c.id, c.number, c.name))))
    }

    fn station_names(&self) -> Result<Names<i64>, PlayerError> {
        let r = self.radio.as_ref().ok_or_else(|| off("radio is"))?;
        let all = r.store.favorites().map_err(|e| PlayerError::Radio(e.to_string()))?;
        Ok(Names::numbered((1..).zip(all).filter_map(|(i, s)| Some((s.fav_id?, i, s.name)))))
    }

    fn playlist_names(&self) -> Result<Names<i64>, PlayerError> {
        if !self.music_enabled() {
            return Err(off("music is"));
        }
        let all = self.db.playlists().map_err(|e| PlayerError::BadRequest(e.to_string()))?;
        Ok(Names::plain(all.into_iter().map(|p| (p.id, p.name))))
    }

    fn online_names(&self) -> Result<Names<i64>, PlayerError> {
        let o = self.online().ok_or_else(|| off("online videos are"))?;
        let all = o.store.playlists().map_err(|e| PlayerError::Video(e.to_string()))?;
        Ok(Names::plain(all.into_iter().map(|p| (p.id, p.name))))
    }

    fn page_names(&self) -> Result<Names<i64>, PlayerError> {
        let w = self.web.as_ref().ok_or_else(|| off("web pages are"))?;
        Ok(Names::plain(w.store.list().into_iter().map(|b| (b.id, b.name))))
    }

    /// The information pages, always written as their numbers (which the
    /// app's page editor assigns).
    fn info_names(&self) -> Result<Names<usize>, PlayerError> {
        let i = self.info.as_ref().ok_or_else(|| off("information pages are"))?;
        let mut n = Names::numbered((0..).zip(&i.settings().pages).map(|(i, p)| (i, i as u32 + 1, p.name.clone())));
        for (p, i) in n.all.iter_mut().zip(&n.numbers) {
            p.value = i.to_string();
        }
        Ok(n)
    }

    fn lights_or(&self) -> Result<&Arc<crate::lights::LightsCtl>, PlayerError> {
        self.lights.as_ref().ok_or_else(|| off("the lights are"))
    }

    /// The room named, or without a name that of the music lights, else
    /// all of them.
    fn light_rooms(&self, name: Option<&str>) -> Result<Vec<u32>, PlayerError> {
        let l = self.lights_or()?;
        let all = l.rooms();
        if let Some(n) = name {
            return Ok(vec![Names::plain(all.into_iter().map(|r| (r.0, r.1))).find(n)?]);
        }
        if let Some(r) = l.stored().room.filter(|r| all.iter().any(|a| a.0 == *r)) {
            return Ok(vec![r]);
        }
        let rooms: Vec<u32> = all.into_iter().filter(|r| r.2).map(|r| r.0).collect();
        if rooms.is_empty() { Err(PlayerError::NoSuchItem) } else { Ok(rooms) }
    }

    /// What there is to choose from for an action's value: as it is
    /// written, and as it is called.
    pub fn choices(&self, what: Choice, lang: Lang) -> Vec<(String, String)> {
        fn list<T>(n: Result<Names<T>, PlayerError>) -> Vec<(String, String)> {
            n.map(|n| n.all.into_iter().map(|x| (x.value, x.text)).collect()).unwrap_or_default()
        }
        let light = |f: &dyn Fn(&crate::lights::LightsCtl) -> Vec<(String, String)>| {
            self.lights.as_ref().map(|l| f(l)).unwrap_or_default()
        };
        match what {
            Choice::Channel => list(self.channel_names()),
            Choice::Station => list(self.station_names()),
            Choice::Playlist => list(self.playlist_names()),
            Choice::OnlinePlaylist => list(self.online_names()),
            Choice::Page => list(self.page_names()),
            Choice::InfoPage => list(self.info_names()),
            Choice::Room => light(&|l| {
                let mut r = l.rooms();
                r.sort_by_key(|r| !r.2);
                r.into_iter().map(|r| (r.1.clone(), r.1)).collect()
            }),
            Choice::Scene => light(&|l| list(Ok(Names::plain(scenes(l))))),
            Choice::Atmosphere => light(&|l| list(Ok(Names::plain(atmospheres(l))))),
            Choice::Routine => light(&|l| list(Ok(Names::plain(routines(l))))),
            Choice::Key => {
                crate::keys::KNOWN.iter().map(|k| (k.0.into(), crate::keys::Key::Cec(k.1).text(lang))).collect()
            }
        }
    }

    /// What an action is called, an information page with its name.
    pub fn act_text(&self, d: &Do, lang: Lang) -> String {
        let page = || {
            let n = self.info_names().ok()?;
            let i = n.find(d.value.as_deref().unwrap_or("1")).ok()?;
            Some(info_text(d.action, n.numbers[i], &n.all[i].name, lang))
        };
        (d.action.name == "info_page").then(page).flatten().unwrap_or_else(|| d.text(lang))
    }

    /// An action the list shows once for each thing it can be given,
    /// because there are few: the information pages. As they are written
    /// and as they are called; `None`: the list shows the action itself.
    pub fn each(&self, a: &'static Action, lang: Lang) -> Option<Vec<(String, String)>> {
        if a.name != "info_page" {
            return None;
        }
        let first = Do { action: a, value: None };
        let pages = self.info_names().map(|n| n.numbers).unwrap_or_default();
        let mut all: Vec<Do> = pages.iter().map(|i| Do { action: a, value: (*i > 1).then(|| i.to_string()) }).collect();
        if all.is_empty() {
            all.push(first);
        }
        Some(all.iter().map(|d| (d.name(), self.act_text(d, lang))).collect())
    }

    /// Whether the part of the player an action belongs to is switched on.
    pub fn can(&self, a: &Action) -> bool {
        let radio = self.radio.is_some();
        match a.name {
            "channel_up" | "channel_down" => self.tv_enabled() || radio,
            "radio" | "station" => radio,
            "record" => self.videos.as_ref().is_some_and(|v| v.recorder.is_some()),
            "teletext" => self.tv_enabled() && self.teletext.enabled(),
            _ if a.group == "tv" => self.tv_enabled(),
            "music" | "playlist" | "shuffle" | "repeat" => self.music_enabled(),
            "surround" | "surround_next" => self.music_enabled() || radio,
            "online_playlist" => self.online().is_some(),
            "web" => self.web.is_some(),
            "info_page" => self.info.is_some(),
            "tv_power" | "tv_on" | "tv_off" => self.power.cec().is_some(),
            "volume" => self.volume_kind() == VolumeKind::Software,
            _ if a.group == "lights" => self.lights.is_some(),
            _ => true,
        }
    }

    /// Switch the TV on (`Some(true)`), to standby (`Some(false)`) or the
    /// other way round (`None`) by HDMI-CEC (0.8.27, a remote control's
    /// power key; since 0.8.33 also the app's button). On: the TV shows
    /// the player, and what `[cec] tv_on` or `tv_on_idle` says starts, as
    /// when it is switched on with its own remote; with nothing on, also if
    /// the TV was on already (0.8.39). To standby: as when the
    /// TV goes off by itself, what plays pauses or stops
    /// (`[cec] on_tv_standby`), but the TV is not woken again.
    pub async fn tv_power(self: &Arc<Self>, on: Option<bool>) -> Result<(), PlayerError> {
        let Some(cec) = self.power.cec().cloned() else {
            return Err(PlayerError::BadRequest("no HDMI-CEC: the TV cannot be switched".into()));
        };
        let c = cec.clone();
        let state =
            tokio::task::spawn_blocking(move || c.tv_power()).await.map_err(|e| PlayerError::Video(e.to_string()))?;
        // Going off as we told it: it may still say it is on.
        let going_off = self.tv.lock().unwrap().sent_off.map(|t| t.elapsed()).filter(|t| *t < tvpower_ctl::GOING_OFF);
        let is_on = going_off.is_none() && state.as_ref().is_ok_and(|s| s.is_on());
        if on.unwrap_or(!is_on) {
            if is_on && cec.state().we_are_active() && self.what_is_on().is_some() {
                return Ok(());
            }
            let wait = going_off.map_or(std::time::Duration::ZERO, |t| tvpower_ctl::GOING_OFF - t);
            return self.tv_switch_on(!is_on, wait).await;
        }
        // Off already: nothing to do. A TV that does not say gets the
        // standby anyway.
        if matches!(&state, Ok(s) if !s.is_on()) || matches!(state, Err(prmp_cec::Error::NotConnected)) {
            tracing::info!("the TV is off already");
            self.emit_status(); // the apps may not know yet
            return Ok(());
        }
        tracing::info!("switching the TV to standby, as asked");
        // As after a key of its remote: `rewake` does not undo it.
        self.tv.lock().unwrap().last_key = Some(Instant::now());
        let c = cec.clone();
        let r = tokio::task::spawn_blocking(move || c.standby(LA_TV)).await;
        match r {
            Ok(Ok(())) => {
                // The apps show it at once, not when the TV says so.
                cec.assume_tv(prmp_cec::PowerStatus::ToStandby);
                self.tv.lock().unwrap().sent_off = Some(Instant::now());
                self.power.tv_went_off();
                self.on_tv_off(tvpower_ctl::Away::Standby(None)).await;
                self.emit_status();
                Ok(())
            }
            Ok(Err(e)) => Err(PlayerError::Video(format!("CEC: the TV did not take the standby: {e}"))),
            Err(e) => Err(PlayerError::Video(e.to_string())),
        }
    }

    /// Change a picture setting of the video playing (see
    /// [`crate::video::view`]).
    pub async fn video_view(&self, what: &str, value: &str) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(|| PlayerError::BadRequest("no video is playing".into()))?;
        let r = a.mpv.set_view(what, value).await;
        self.emit_status();
        let v = r.map_err(|e| match e {
            crate::video::mpv::MpvError::Command(m) => PlayerError::BadRequest(m),
            e => PlayerError::Video(e.to_string()),
        })?;
        tracing::info!("video: {what} {v}");
        Ok(())
    }

    /// Sound later (positive) or earlier than the picture, in ms.
    pub async fn video_audio_delay(&self, ms: i64) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(|| PlayerError::BadRequest("no video is playing".into()))?;
        let r = a.mpv.set_audio_delay(ms).await;
        self.emit_status();
        r.map_err(|e| PlayerError::Video(e.to_string()))
    }

    /// mpv's statistics on the TV, on or off.
    pub async fn video_info(&self, on: bool) -> Result<(), PlayerError> {
        let a = self.active_video().ok_or_else(|| PlayerError::BadRequest("no video is playing".into()))?;
        if a.mpv.view().info != on {
            a.mpv.toggle_info().await.map_err(|e| PlayerError::Video(e.to_string()))?;
        }
        self.emit_status();
        Ok(())
    }
}

/// Every room's scenes: `Room/Scene`.
fn scenes(l: &crate::lights::LightsCtl) -> Vec<((u32, u32), String)> {
    let setup = l.setup();
    let of = |(id, name, _): (u32, String, bool)| {
        setup.meta(id).scenes.into_iter().map(move |s| ((id, s.id), format!("{name}/{}", s.name)))
    };
    l.rooms().into_iter().flat_map(of).collect()
}

/// Every atmosphere in every room: `Room/Atmosphere`.
fn atmospheres(l: &crate::lights::LightsCtl) -> Vec<((u32, String), String)> {
    let palettes = l.setup().palettes;
    let of = |(id, name, _): (u32, String, bool)| {
        palettes.iter().map(move |p| ((id, p.id.clone()), format!("{name}/{}", p.name))).collect::<Vec<_>>()
    };
    l.rooms().into_iter().filter(|r| r.2).flat_map(of).collect()
}

fn routines(l: &crate::lights::LightsCtl) -> Vec<(u32, String)> {
    l.setup().routines.into_iter().map(|r| (r.id, r.name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_are_found_by_name_or_number() {
        let n = Names::numbered([(10, 1, "Probe TV".to_string()), (20, 2, "Zwei".into()), (30, 3, "zwei".into())]);
        let values: Vec<_> = n.all.iter().map(|n| n.value.as_str()).collect();
        assert_eq!(values, ["Probe TV", "2", "3"], "a name that is there twice: by number");
        assert_eq!(n.all[1].text, "2  Zwei");
        assert_eq!(n.find("probe tv").unwrap(), 10);
        assert_eq!(n.find("1").unwrap(), 10);
        assert_eq!(n.find("3").unwrap(), 30);
        assert_eq!(n.find("zwei").unwrap(), 20, "the first of them");
        assert!(matches!(n.find("4"), Err(PlayerError::NoSuchItem)));
        let p = Names::plain([(1, "Evening".to_string()), (2, "2".into())]);
        assert_eq!(p.find("EVENING").unwrap(), 1);
        assert_eq!(p.find("2").unwrap(), 2, "a name that is a number");
        assert!(p.find("1").is_err());
    }

    #[test]
    fn an_information_page_is_called_by_its_name_too() {
        let a = Do::parse("info_page").unwrap().action;
        assert_eq!(info_text(a, 2, "Wetter ", Lang::De), "Infoseite 2: Wetter");
        assert_eq!(info_text(a, 1, " ", Lang::En), "Information page 1");
    }

    #[test]
    fn every_preset_has_a_name() {
        let names: Vec<_> = PRESET_NAMES.iter().map(|p| p.0).collect();
        assert_eq!(names, UpmixParams::PRESETS);
    }
}
