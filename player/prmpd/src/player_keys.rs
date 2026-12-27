//! The keys of remote controls (0.8.47): from the TV's remote by HDMI-CEC
//! and from remote controls of the player's own, all through one task
//! ([`Player::keys_run`]), which tells short presses from long ones. What a
//! key does, in this order:
//!
//! 1. A channel number being typed, the TV guide, teletext, an information
//!    page or a web page on the TV: the keys they use are theirs.
//! 2. What it is assigned to: in an app or with `prmpctl` (stored with the
//!    player's settings), else in the configuration (`[input] keys`).
//! 3. What it always does ([`Player::key_usual`]).
//!
//! Also the typing of channel and station numbers, with what is typed on
//! the TV, and the short messages other keys show there.

use super::*;
use crate::actions::Do;
use crate::keys::{self, Event, Holds, Key, Phase, Press, Role, Slot};
use crate::video::card::Card;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

/// The remote controls connected to the player: input device and name.
pub type Remotes = Arc<Mutex<BTreeMap<PathBuf, String>>>;

/// Keys followed from one to another that stands for it, at most.
const CHAIN: usize = 8;
/// A message on the TV stays this long.
pub(super) const NOTICE_MS: u64 = 2500;
/// The number chosen stays while the channel or station opens (at most
/// this long), and a little once it is there.
const OPENING_MS: u64 = 30_000;
const ARRIVED_MS: u64 = 3000;
/// What the TV shows is checked this often while a message is there.
const FOLLOW: Duration = Duration::from_millis(100);

/// The keys' part of the player.
pub struct Keys {
    /// What the configuration assigns, by [`Slot::name`].
    config: BTreeMap<String, String>,
    to: UnboundedSender<Event>,
    inbox: Mutex<Option<UnboundedReceiver<Event>>>,
    /// Someone wants to know the next key.
    learner: Mutex<Option<oneshot::Sender<Press>>>,
    typed: Mutex<Typed>,
    /// Counts the messages on the TV: only the last one is shown.
    notices: std::sync::atomic::AtomicU64,
    /// The last one: its number, and until when it shows.
    notice: Mutex<Option<(u64, Card, Instant)>>,
    /// One is drawn at a time.
    drawing: tokio::sync::Mutex<()>,
    /// The remote controls connected now (filled in by [`crate::input`]).
    pub remotes: Remotes,
}

/// A channel or station number being typed.
#[derive(Debug, Default)]
struct Typed {
    digits: String,
    /// Counts key presses: the wait of an earlier one is over.
    seq: u64,
}

/// Where a message on the TV is.
enum Place {
    /// Over an information page.
    Page,
    Video(Arc<crate::video::mpv::Mpv>),
    Web,
    /// On the black screen.
    Black,
}

impl Place {
    fn name(&self) -> &'static str {
        match self {
            Place::Page => "the information page",
            Place::Video(_) => "the video",
            Place::Web => "the web page",
            Place::Black => "the black screen",
        }
    }
}

/// The longest number, in digits.
const DIGITS: usize = 4;

/// What a key stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meaning {
    /// The key itself, or the one it acts as.
    pub key: Key,
    /// What is assigned to it; `None`: what the key always does.
    pub act: Option<Do>,
}

impl Meaning {
    /// Whether its work goes on beside what is open on the TV: a guide,
    /// teletext or a page stays there (0.8.57: the same keys for all of
    /// them, assigned or not).
    pub fn beside(&self) -> bool {
        match (&self.act, &self.key) {
            (Some(d), _) => d.action.beside,
            (None, Key::Cec(c)) => matches!(
                *c,
                key::PLAY
                    | key::PAUSE
                    | key::PAUSE_PLAY_FUNCTION
                    | key::FORWARD
                    | key::FAST_FORWARD
                    | key::BACKWARD
                    | key::REWIND
                    | key::POWER_OFF_FUNCTION
                    | key::POWER_ON_FUNCTION
                    | keys::POWER_TOGGLE
                    | keys::RECORD
            ),
            _ => false,
        }
    }
}

/// What `slot` stands for, following keys that act as another; `None`: a
/// key held down that does nothing of its own then.
pub fn meaning(slot: &Slot, assigned: impl Fn(&Slot) -> Option<Do>) -> Option<Meaning> {
    let (mut key, mut long) = (slot.key.clone(), slot.long);
    for _ in 0..CHAIN {
        match assigned(&Slot { key: key.clone(), long }) {
            Some(d) => match d.key() {
                Some(k) => (key, long) = (k, false),
                None => return Some(Meaning { key, act: Some(d) }),
            },
            // Held: as the key it acts as, held.
            None if long => key = assigned(&Slot { key, long: false })?.key()?,
            None => break,
        }
    }
    (!long).then_some(Meaning { key, act: None })
}

/// Whether a number beginning with `digits` could be longer.
fn could_go_on(digits: &str, numbers: &[u32]) -> bool {
    let n = digits.trim_start_matches('0');
    digits.len() < DIGITS
        && (n.is_empty()
            || numbers.iter().any(|m| {
                let m = m.to_string();
                m.len() > n.len() && m.starts_with(n)
            }))
}

/// Whether a key waits while something starts, as its meaning depends on
/// what is on. Sound, lights and stop need not, nor do steps while a
/// `channel` starts: they go on from it.
pub fn waits_for_start(m: &Meaning, channel: bool) -> bool {
    match (&m.act, &m.key) {
        (Some(d), _) => match d.action.name {
            "volume_up" | "volume_down" | "mute" | "volume" | "stop" | "none" => false,
            "channel_up" | "channel_down" => !channel,
            _ => d.action.group != "lights",
        },
        (None, Key::Cec(key::VOLUME_UP | key::VOLUME_DOWN | key::MUTE | key::STOP)) => false,
        (None, Key::Cec(key::CHANNEL_UP | key::CHANNEL_DOWN | key::UP | key::DOWN)) => !channel,
        // A number is shown while it is typed.
        (None, Key::Cec(key::NUMBER_0..=key::NUMBER_9)) => !channel,
        _ => true,
    }
}

/// Log a key that does nothing here, at info the first time each, so the
/// log shows which keys a TV passes on (`from` none) or a remote control
/// of the player's own sends (`from` its name), and what to call them.
pub fn unused_key(k: &Key, from: Option<&str>) {
    static SEEN: Mutex<std::collections::BTreeSet<Key>> = Mutex::new(std::collections::BTreeSet::new());
    let name = k.name();
    let line = match from {
        None => format!("CEC: the TV passed on the key {name}; it does nothing unless assigned"),
        Some(r) => format!("remote control \"{r}\": the key {name} does nothing unless assigned"),
    };
    if SEEN.lock().unwrap().insert(k.clone()) {
        tracing::info!("{line}");
    } else {
        tracing::debug!("{line}");
    }
}

impl Keys {
    pub fn new(cfg: &crate::config::InputConfig) -> Keys {
        let (config, bad) = crate::actions::read_assigned(&cfg.keys);
        for b in bad {
            tracing::warn!("[input] keys: {b}");
        }
        let (to, inbox) = tokio::sync::mpsc::unbounded_channel();
        Keys {
            config,
            to,
            inbox: Mutex::new(Some(inbox)),
            learner: Mutex::new(None),
            typed: Default::default(),
            notices: Default::default(),
            notice: Default::default(),
            drawing: Default::default(),
            remotes: Default::default(),
        }
    }

    /// Where key events go.
    pub fn sender(&self) -> UnboundedSender<Event> {
        self.to.clone()
    }

    /// An event from the TV's remote.
    pub(super) fn tv_key(&self, key: Option<Key>, phase: Phase) {
        let _ = self.to.send(Event { key, phase, from: None, at: Instant::now() });
    }
}

/// A key's assignment, for [`Player::keys_assigned`].
pub struct Assigned {
    pub slot: Slot,
    pub act: Do,
    /// In an app or with `prmpctl`, not in the configuration.
    pub by_app: bool,
}

impl Player {
    /// Digits of a channel number wait this long for more.
    pub fn number_wait(&self) -> Duration {
        let ms = self.state.lock().unwrap().number_wait_ms;
        ms.map_or_else(|| Duration::from_secs_f64(self.cfg.input.number_wait), |ms| Duration::from_millis(ms.into()))
    }

    /// A key held this long is a long press.
    pub fn long_press(&self) -> Duration {
        let ms = self.state.lock().unwrap().long_press_ms;
        ms.map_or_else(|| Duration::from_secs_f64(self.cfg.input.long_press), |ms| Duration::from_millis(ms.into()))
    }

    /// What `slot` is assigned to, if to anything.
    fn assigned(&self, slot: &Slot) -> Option<Do> {
        let look = |name: &str| {
            let own = self.state.lock().unwrap().remote_keys.get(name).cloned();
            own.or_else(|| self.keys.config.get(name).cloned())
        };
        let a = look(&slot.name()).or_else(|| match slot.key {
            // Before 0.8.47 these keys had no names of their own.
            Key::Usage(_) => look(&Slot { key: Key::linux(keys::UNKNOWN), long: slot.long }.name()),
            _ => None,
        })?;
        Do::parse(&a).ok().filter(|d| d.action.name != "usual")
    }

    pub(super) fn key_meaning(&self, slot: &Slot) -> Option<Meaning> {
        meaning(slot, |s| self.assigned(s))
    }

    /// Every assignment, in the order of the keys.
    pub fn keys_assigned(&self) -> Vec<Assigned> {
        let mut all: BTreeMap<String, (String, bool)> =
            self.keys.config.iter().map(|(k, a)| (k.clone(), (a.clone(), false))).collect();
        for (k, a) in &self.state.lock().unwrap().remote_keys {
            all.insert(k.clone(), (a.clone(), true));
        }
        let mut list: Vec<Assigned> = all
            .iter()
            .filter_map(|(k, (a, by_app))| {
                Some(Assigned { slot: Slot::parse(k)?, act: Do::parse(a).ok()?, by_app: *by_app })
            })
            .collect();
        // As on a remote control; keys without a name of prmp's own last.
        list.sort_by_key(|a| {
            let name = a.slot.key.name();
            (keys::KNOWN.iter().position(|k| k.0 == name).unwrap_or(usize::MAX), a.slot.long)
        });
        list
    }

    /// Assign keys to actions (`None`: no longer, so the configuration or
    /// the key's own function counts), and set the waiting times. Nothing
    /// changes if any of it is wrong. Gives the names of the keys.
    pub fn keys_assign(
        &self,
        assign: &BTreeMap<String, Option<String>>,
        number_wait: Option<f64>,
        long_press: Option<f64>,
    ) -> Result<Vec<String>, PlayerError> {
        let bad = PlayerError::BadRequest;
        let mut changes = Vec::new();
        for (k, a) in assign {
            let slot = Slot::parse(k).ok_or_else(|| bad(format!("no key \"{k}\"")))?;
            let act = a.as_deref().map(Do::parse).transpose().map_err(bad)?;
            // "As usual" where nothing else is said need not be stored.
            let usual = act.as_ref().is_some_and(|d| d.action.name == "usual");
            changes.push((slot.name(), act.filter(|_| !usual || self.keys.config.contains_key(&slot.name()))));
        }
        let ms = |s: Option<f64>, what: &str, range: std::ops::RangeInclusive<f64>| match s {
            Some(s) if !range.contains(&s) => {
                Err(bad(format!("{what} must be from {} to {} seconds", range.start(), range.end())))
            }
            s => Ok(s.map(|s| (s * 1000.0).round() as u32)),
        };
        let number_wait = ms(number_wait, "number_wait", crate::config::NUMBER_WAIT)?;
        let long_press = ms(long_press, "long_press", crate::config::LONG_PRESS)?;
        let names = changes.iter().map(|c| c.0.clone()).collect();
        {
            let mut st = self.state.lock().unwrap();
            for (k, act) in changes {
                match act {
                    Some(d) => st.remote_keys.insert(k, d.name()),
                    None => st.remote_keys.remove(&k),
                };
            }
            st.number_wait_ms = number_wait.or(st.number_wait_ms);
            st.long_press_ms = long_press.or(st.long_press_ms);
        }
        self.save();
        self.emit(json!({"type": "keys"}));
        Ok(names)
    }

    /// The next key pressed on a remote control, short or long; it does
    /// nothing else. `None`: none came within `wait`, or someone else asked.
    pub async fn key_learn(&self, wait: Duration) -> Option<Press> {
        let (tx, rx) = oneshot::channel();
        *self.keys.learner.lock().unwrap() = Some(tx);
        tokio::time::timeout(wait, rx).await.ok()?.ok()
    }

    fn learning(&self) -> bool {
        self.keys.learner.lock().unwrap().as_ref().is_some_and(|l| !l.is_closed())
    }

    /// Hand a press to who asked for the next key; false: nobody did.
    fn learnt(&self, p: &Press) -> bool {
        let l = self.keys.learner.lock().unwrap().take();
        l.is_some_and(|l| l.send(p.clone()).is_ok())
    }

    /// What holding `k` does now.
    fn key_role(&self, k: &Key) -> Role {
        if self.learning() {
            return Role { long: true, ..Role::default() };
        }
        let repeats = |m: &Meaning| m.act.as_ref().map_or_else(|| m.key.repeats(), Do::repeats);
        let short = self.key_meaning(&Slot { key: k.clone(), long: false });
        let taken = short.as_ref().and_then(|s| self.key_taken(k, s));
        let long = if taken.is_some() { None } else { self.key_meaning(&Slot { key: k.clone(), long: true }) };
        Role {
            long: long.is_some(),
            repeats: match taken {
                Some(code) => Key::Cec(code).repeats(),
                None => short.as_ref().is_some_and(repeats),
            },
            long_repeats: long.as_ref().is_some_and(repeats),
        }
    }

    /// Turn the keys' events into presses and act on them, one after the
    /// other, for as long as the player runs.
    pub async fn keys_run(self: Arc<Self>) {
        let Some(mut inbox) = self.keys.inbox.lock().unwrap().take() else { return };
        let mut holds = Holds::default();
        loop {
            let until = holds.deadline().map(tokio::time::Instant::from_std);
            let presses: Vec<Press> = tokio::select! {
                // First what has come: a key may be up already.
                biased;
                e = inbox.recv() => match e {
                    Some(e) => holds.event(e, self.long_press(), |k| self.key_role(k)),
                    None => return,
                },
                _ = tokio::time::sleep_until(until.unwrap_or_else(tokio::time::Instant::now)), if until.is_some() => {
                    holds.expired(Instant::now()).into_iter().collect()
                }
            };
            for p in presses {
                if self.learnt(&p) {
                    tracing::info!("a key was asked for: {}", p.slot.name());
                    holds.mute();
                    continue;
                }
                self.key_press(p).await;
            }
        }
    }

    /// Act on a press. A key that takes long (mpv does not answer, a
    /// channel is slow to end) does not hold up those after it (0.8.43).
    pub async fn key_press(self: &Arc<Self>, p: Press) {
        self.keys_seen.fetch_add(1, Ordering::Relaxed);
        // Between two channels nothing is on: OK would be Play, not the
        // guide. So it has its turn after the start.
        let starting = self.starting.lock().unwrap().as_ref().map(|s| s["kind"] == "channel");
        if let Some(channel) = starting
            && self.key_meaning(&p.slot).is_some_and(|m| waits_for_start(&m, channel))
        {
            let _ = tokio::time::timeout(KEY_START, self.op.lock()).await;
        }
        let me = self.clone();
        let mut key = tokio::spawn(async move {
            let begun = Instant::now();
            let name = p.slot.name();
            me.key_act(p).await;
            let took = begun.elapsed();
            if took >= KEY_SLOW {
                tracing::info!("remote control: the key {name} took {:.1} s", took.as_secs_f64());
            }
        });
        // Not over by then: it goes on by itself.
        let _ = tokio::time::timeout(KEY_WAIT, &mut key).await;
    }

    /// [`Player::key_press`] for an action that acts as a key (a future of
    /// its own, as keys do actions).
    pub(super) fn key_press_later(self: &Arc<Self>, p: Press) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let me = self.clone();
        Box::pin(async move { me.key_press(p).await })
    }

    /// The code under which what is open on the TV takes key `k` (which
    /// stands for `m`), if it does.
    fn key_taken(&self, k: &Key, m: &Meaning) -> Option<u8> {
        // The key that opened something closes it, whichever it is.
        let opens = |names: &[&str]| m.act.as_ref().is_some_and(|d: &Do| names.contains(&d.action.name));
        let takes = |c: u8| {
            if self.number_open() && matches!(c, key::SELECT | key::EXIT) {
                true
            } else if self.screen_guide_open() {
                !opens(&["guide", "guide_page"]) && guide_ctl::guide_key(c, self.records()).is_some()
            } else if self.guide_page_open() {
                !opens(&["guide", "guide_page"]) && self.guide_page_takes(c)
            } else if self.teletext_open() {
                !opens(&["teletext"]) && ttx_ctl::ttx_key(c).is_some()
            } else if self.info_open() {
                !opens(&["info_page"]) && self.info_takes(c)
            } else {
                self.web_session().is_some() && web_ctl::web_takes(c)
            }
        };
        // The key itself; or the one it acts as.
        k.code().filter(|c| takes(*c)).or_else(|| m.key.code().filter(|c| m.act.is_none() && takes(*c)))
    }

    /// Give a key to what is open on the TV.
    async fn key_to_open(self: &Arc<Self>, code: u8) {
        if self.number_open() && matches!(code, key::SELECT | key::EXIT) {
            if code == key::SELECT { self.number_go() } else { self.number_back() }
        } else if self.screen_guide_open() {
            self.screen_guide_remote(code).await;
        } else if self.guide_page_open() {
            self.guide_page_remote(code).await;
        } else if self.teletext_open() {
            self.teletext_remote(code).await;
        } else if self.info_open() {
            self.info_remote(code);
        } else if let Some(s) = self.web_session() {
            self.web_remote(&s, code).await;
        }
    }

    /// Do what a key stands for now (see the module).
    async fn key_act(self: &Arc<Self>, p: Press) {
        let from = p.from.as_deref();
        if from.is_some() {
            self.tv.lock().unwrap().last_key = Some(Instant::now());
        }
        let Some(m) = self.key_meaning(&p.slot) else { return };
        tracing::debug!(
            "key {} from {}: {}",
            p.slot.name(),
            from.unwrap_or("the TV"),
            m.act.as_ref().map_or_else(|| format!("as usual ({})", m.key.name()), Do::name)
        );
        if !p.slot.long
            && let Some(code) = self.key_taken(&p.slot.key, &m)
        {
            self.key_to_open(code).await;
            return;
        }
        // Volume (unless assigned otherwise) whatever the TV shows: it
        // would close the guide or teletext.
        let volume = match (&m.act, &m.key) {
            (None, Key::Cec(key::VOLUME_UP)) => Some("up"),
            (None, Key::Cec(key::VOLUME_DOWN)) => Some("down"),
            (None, Key::Cec(key::MUTE)) => Some("mute"),
            _ => None,
        };
        if let Some(cmd) = volume {
            if let Err(e) = self.volume(cmd, None).await {
                tracing::debug!("key {}: {e}", p.slot.name());
            }
            return;
        }
        // Another key closes what is open, unless it works beside it.
        let digit = match (&m.act, &m.key) {
            (None, Key::Cec(c @ key::NUMBER_0..=key::NUMBER_9)) => Some(c - key::NUMBER_0),
            _ => None,
        };
        if digit.is_none() {
            self.number_forget();
        }
        let does = |name: &str| m.act.as_ref().is_some_and(|d| d.action.name == name);
        let beside = m.beside();
        if !beside && !does("guide") && self.screen_guide_open() {
            self.screen_guide_close().await;
        }
        if !beside && !does("teletext") && self.teletext_open() {
            self.teletext_hide().await;
        }
        if !beside && !does("info_page") {
            self.info_hide();
        }
        if !beside && !does("guide_page") {
            self.guide_page_hide();
        }
        let act = m.act.clone().or_else(|| m.key.usual().and_then(|a| Do::parse(a).ok()));
        match act {
            Some(d) => {
                if let Err(e) = self.remote_do(&d).await {
                    tracing::info!("key {}: {}: {e}", p.slot.name(), d.name());
                    self.show_trouble(&d, &e);
                }
            }
            None => {
                if let Err(e) = self.key_usual(&m.key, from).await {
                    tracing::debug!("key {}: {e}", p.slot.name());
                }
            }
        }
    }

    /// What a key does that is assigned to nothing.
    async fn key_usual(self: &Arc<Self>, k: &Key, from: Option<&str>) -> Result<(), PlayerError> {
        let Some(code) = k.code() else {
            unused_key(k, from);
            return Ok(());
        };
        let video = self.active_video();
        // The radio plays (or is paused): channel and number keys choose stations.
        let radio = video.is_none() && self.radio_session().is_some();
        let tv_on = video.as_ref().is_some_and(|a| a.channel.is_some());
        match code {
            // Live TV: OK, the guide key or the channel list key
            // (Samsung) show the guide on the TV; the guide key
            // also starts TV.
            key::SELECT if tv_on => self.screen_guide_show(None).await,
            // The teletext key and the colour keys open teletext.
            k if tv_on && ttx_ctl::opens_teletext(k) && self.teletext.enabled() => {
                self.teletext_show(None, None, None).await
            }
            key::ELECTRONIC_PROGRAM_GUIDE | key::AN_CHANNELS_LIST if self.tv_enabled() => {
                self.screen_guide_show(None).await
            }
            key::DISPLAY_INFORMATION if tv_on => {
                self.tv_banner_again().await;
                Ok(())
            }
            key::PLAY => self.play(None, true).await,
            key::PAUSE | key::PAUSE_PLAY_FUNCTION | key::SELECT => self.toggle(true).await,
            key::STOP => {
                self.stop("the Stop key").await;
                Ok(())
            }
            key::FORWARD | key::FAST_FORWARD => self.next().await,
            key::BACKWARD | key::REWIND => self.previous().await,
            // Radio: channel keys and up/down step through the
            // favourites, number keys choose one.
            key::CHANNEL_UP | key::CHANNEL_DOWN | key::UP | key::DOWN if radio => {
                let step = if code == key::CHANNEL_UP || code == key::UP { 1 } else { -1 };
                self.radio_play(radio_ctl::RadioPick::Step(step), true).await
            }
            // Live TV: channel keys, and up/down (not every TV
            // passes the channel keys on); they also switch TV on.
            key::CHANNEL_UP | key::CHANNEL_DOWN if self.tv_enabled() => {
                let step = if code == key::CHANNEL_UP { 1 } else { -1 };
                self.tv_step(step).await
            }
            // Back during live TV, or a "last channel" key: the channel
            // watched before (0.8.33).
            key::EXIT if tv_on => self.tv_play(tv_ctl::Pick::Previous, true).await,
            key::PREVIOUS_CHANNEL if self.tv_enabled() && !radio => self.tv_play(tv_ctl::Pick::Previous, true).await,
            key::UP | key::DOWN if tv_on || self.tv_starting() => {
                self.tv_step(if code == key::UP { 1 } else { -1 }).await
            }
            key::NUMBER_0..=key::NUMBER_9 if radio || self.tv_enabled() => {
                self.number_digit(code - key::NUMBER_0);
                Ok(())
            }
            key::LEFT | key::RIGHT if tv_on => Ok(()),
            key::LEFT | key::RIGHT if video.is_some() => {
                self.video_nudge(video.as_ref().unwrap(), code == key::RIGHT).await;
                Ok(())
            }
            keys::RECORD if tv_on => self.record_toggle(),
            // A remote control of the player's own (0.8.27): power and
            // volume (a TV keeps its own keys for these), subtitles.
            keys::POWER_TOGGLE | key::POWER_OFF_FUNCTION | key::POWER_ON_FUNCTION if from.is_some() => {
                self.tv_power(match code {
                    key::POWER_OFF_FUNCTION => Some(false),
                    key::POWER_ON_FUNCTION => Some(true),
                    _ => None,
                })
                .await
            }
            keys::SUBTITLES if video.is_some() => self.next_track("sub").await,
            _ => {
                unused_key(k, from);
                Ok(())
            }
        }
    }

    // ---- typing a channel's or station's number ----

    /// A number is being typed.
    fn number_open(&self) -> bool {
        !self.keys.typed.lock().unwrap().digits.is_empty()
    }

    /// Another key: what was typed so far is given up, and gone from the TV.
    fn number_forget(self: &Arc<Self>) {
        let mut t = self.keys.typed.lock().unwrap();
        t.seq += 1;
        if !std::mem::take(&mut t.digits).is_empty() {
            drop(t);
            self.notice_end();
        }
    }

    /// The radio is on, so the numbers are stations'.
    fn number_radio(&self) -> bool {
        self.active_video().is_none() && self.radio_session().is_some()
    }

    /// What numbers there are, with their names.
    fn number_list(&self) -> Vec<(u32, String)> {
        if self.number_radio() {
            let f = self.radio.as_ref().and_then(|r| r.store.favorites().ok()).unwrap_or_default();
            return (1..).zip(f.into_iter().map(|s| s.name)).collect();
        }
        let all = self.channels().ok().and_then(|ch| ch.list().ok()).unwrap_or_default();
        all.into_iter().filter(|c| c.number > 0).map(|c| (c.number, c.name)).collect()
    }

    /// A digit: added to the number, which is shown on the TV with what it
    /// stands for so far. The player goes there after a pause
    /// ([`Player::number_wait`]), with OK, or as soon as no longer number
    /// begins like that.
    fn number_digit(self: &Arc<Self>, d: u8) {
        let (digits, seq) = {
            let mut t = self.keys.typed.lock().unwrap();
            t.digits.push(char::from(b'0' + d));
            t.seq += 1;
            (t.digits.clone(), t.seq)
        };
        let list = self.number_list();
        if !could_go_on(&digits, &list.iter().map(|c| c.0).collect::<Vec<_>>()) {
            return self.number_go();
        }
        self.number_shown(&digits, &list, seq);
    }

    /// Back: the last digit is taken away.
    fn number_back(self: &Arc<Self>) {
        let (digits, seq) = {
            let mut t = self.keys.typed.lock().unwrap();
            t.digits.pop();
            t.seq += 1;
            (t.digits.clone(), t.seq)
        };
        self.number_shown(&digits, &self.number_list(), seq);
    }

    /// What the number being typed is one of.
    fn number_kind(&self) -> &'static str {
        let w = self.guide_lang().words();
        if self.number_radio() { w.station } else { w.channel }
    }

    /// Show what is typed so far, and go there unless another key comes.
    fn number_shown(self: &Arc<Self>, digits: &str, list: &[(u32, String)], seq: u64) {
        if digits.is_empty() {
            return self.notice_end();
        }
        let wait = self.number_wait();
        let n = digits.parse().unwrap_or(0);
        let name = list.iter().find(|c| c.0 == n).map_or("…", |c| &c.1);
        self.show_notice(&Card::number(self.number_kind(), digits, name), wait.as_millis() as u64 + 300);
        let p = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            if p.keys.typed.lock().unwrap().seq == seq {
                p.number_go();
            }
        });
    }

    /// Go to the number typed, which stays on the TV meanwhile. In a task
    /// of its own: a channel takes seconds to open, and the next number may
    /// be typed by then.
    fn number_go(self: &Arc<Self>) {
        let digits = {
            let mut t = self.keys.typed.lock().unwrap();
            t.seq += 1;
            std::mem::take(&mut t.digits)
        };
        let Ok(n) = digits.parse::<u32>() else { return };
        let (radio, kind, w) = (self.number_radio(), self.number_kind(), self.guide_lang().words());
        let list = self.number_list();
        let Some((_, name)) = list.into_iter().find(|c| c.0 == n) else {
            tracing::info!("no {} number {n}", if radio { "station" } else { "channel" });
            let none = if radio { w.no_station } else { w.no_channel };
            self.show_notice(&Card::number(kind, &digits, none), NOTICE_MS);
            return;
        };
        let shown = self.show_notice(&Card::number(kind, &digits, &name), OPENING_MS);
        let p = self.clone();
        tokio::spawn(async move {
            let r = if radio {
                p.radio_play(radio_ctl::RadioPick::Number(n), true).await
            } else {
                p.tv_play(tv_ctl::Pick::Number(n), true).await
            };
            let (title, ms) = match r {
                Ok(()) => (name.as_str(), ARRIVED_MS),
                Err(e) => {
                    tracing::info!("number {n}: {e}");
                    (w.not_now, NOTICE_MS)
                }
            };
            // Unless there is something newer to see.
            if p.keys.notices.load(Ordering::SeqCst) == shown {
                p.show_notice(&Card::number(kind, &digits, title), ms);
            }
        });
    }

    // ---- messages on the TV ----

    /// Show a message on the TV for `ms`: over the information page, the
    /// video or the web page, or on the black screen while none is there.
    /// It moves along when that changes (0.8.48): the video ends or the
    /// next one starts, the page closes, the display comes back; before,
    /// it was drawn once, or not at all if nothing was there just then.
    ///
    /// Returns its number: the last one given is what shows.
    pub(super) fn show_notice(self: &Arc<Self>, card: &Card, ms: u64) -> u64 {
        let run = self.keys.notices.fetch_add(1, Ordering::SeqCst) + 1;
        let until = Instant::now() + Duration::from_millis(ms);
        let (p, card) = (self.clone(), card.clone());
        *self.keys.notice.lock().unwrap() = Some((run, card.clone(), until));
        tokio::spawn(async move {
            let last = || p.keys.notices.load(Ordering::SeqCst) == run;
            let (mut at, mut seen) = (None, false);
            loop {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                if !at.as_ref().is_some_and(|a| p.notice_there(a)) {
                    let _one = p.keys.drawing.lock().await;
                    if !last() {
                        return;
                    }
                    at = p.notice_put(&card, left.as_millis() as u64).await;
                    if let (Some(a), false) = (&at, seen) {
                        seen = true;
                        tracing::debug!(
                            "on {}: {} {}",
                            a.name(),
                            card.badge.as_deref().unwrap_or_default(),
                            card.title
                        );
                    }
                }
                tokio::time::sleep(FOLLOW.min(left)).await;
                if !last() {
                    return;
                }
            }
            if !seen {
                tracing::info!(
                    "nothing on the TV to show a message on: {} {}",
                    card.badge.as_deref().unwrap_or_default(),
                    card.title
                );
            }
            if matches!(at, Some(Place::Black)) {
                p.notice_wipe(run).await;
            }
        });
        run
    }

    /// The message shown goes at once.
    fn notice_end(self: &Arc<Self>) {
        let run = self.keys.notices.fetch_add(1, Ordering::SeqCst) + 1;
        let p = self.clone();
        tokio::spawn(async move {
            if let Some(a) = p.active_video() {
                a.mpv.hide_number().await;
            }
            p.notice_wipe(run).await;
        });
    }

    /// Black again, if message `run` is still the last one and nothing
    /// else has come.
    async fn notice_wipe(&self, run: u64) {
        let _one = self.keys.drawing.lock().await;
        if self.keys.notices.load(Ordering::SeqCst) != run || self.page_open() || self.active_video().is_some() {
            return;
        }
        let d = self.display.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if d.shows_picture() {
                d.clear();
            }
        })
        .await;
    }

    /// The number shown now, drawn on the black screen that mpv is about to
    /// take over; false: there is none, or no black screen.
    pub(super) async fn number_on_black(&self) -> bool {
        let _one = self.keys.drawing.lock().await;
        let run = self.keys.notices.load(Ordering::SeqCst);
        let now = self.keys.notice.lock().unwrap().clone();
        let Some((_, card, _)) = now.filter(|(r, c, until)| *r == run && c.number && *until > Instant::now()) else {
            return false;
        };
        let d = self.display.clone();
        tokio::task::spawn_blocking(move || info_ctl::draw_message(&d, &card, false)).await.unwrap_or(false)
    }

    /// Whether the message is still where it was put.
    fn notice_there(&self, at: &Place) -> bool {
        match at {
            Place::Page => self.page_open(),
            _ if self.page_open() => false,
            Place::Video(m) => self.active_video().is_some_and(|a| Arc::ptr_eq(&a.mpv, m)) && !m.has_exited(),
            Place::Web => self.web_session().is_some(),
            Place::Black => {
                self.active_video().is_none() && self.web_session().is_none() && self.display.shows_picture()
            }
        }
    }

    /// Put the message where something is shown now; `None`: nowhere.
    async fn notice_put(&self, card: &Card, ms: u64) -> Option<Place> {
        let (heading, text, level) = card.brief();
        if self.page_message(&heading, &text, level, ms) {
            return Some(Place::Page);
        }
        if let Some(a) = self.active_video() {
            let above_guide = self.screen_guide_open();
            let shown = a.mpv.show_card(&Card { above_guide, ..card.clone() }, ms).await;
            return shown.then_some(Place::Video(a.mpv));
        }
        if let Some(w) = self.web_session() {
            w.browser.show_message(&heading, &text, level, ms).await;
            return Some(Place::Web);
        }
        if !self.display.draws() {
            return None;
        }
        let (d, card) = (self.display.clone(), card.clone());
        // Off since the player was idle, and the TV not known to be off:
        // whoever pressed a key is looking at it.
        let wake = !self.power.tv_off();
        // Something about to play has set its own display mode, or will.
        let readable = self.starting.lock().unwrap().is_none();
        let shown = tokio::task::spawn_blocking(move || {
            if wake {
                d.wake();
            }
            info_ctl::draw_message(&d, &card, readable) || {
                // Not there yet: the TV has only just come on.
                d.refresh();
                info_ctl::draw_message(&d, &card, readable)
            }
        });
        if !shown.await.unwrap_or(false) {
            return None;
        }
        // The idle time starts again.
        if !self.something_plays() {
            self.power.keep_awake();
            self.power.playback_idle();
        }
        Some(Place::Black)
    }

    /// An action did not work: say so on the TV.
    fn show_trouble(self: &Arc<Self>, d: &Do, e: &PlayerError) {
        let lang = self.guide_lang();
        let w = lang.words();
        let why = if matches!(e, PlayerError::NoSuchItem) { w.not_found } else { w.not_now };
        self.show_notice(&Card::notice(&self.act_text(d, lang), why), NOTICE_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(m: &'static [(&str, &str)]) -> impl Fn(&Slot) -> Option<Do> {
        move |s: &Slot| m.iter().find(|(k, _)| *k == s.name()).map(|(_, a)| Do::parse(a).unwrap())
    }

    fn stands_for(slot: &str, m: &'static [(&str, &str)]) -> Option<(String, Option<String>)> {
        meaning(&Slot::parse(slot).unwrap(), table(m)).map(|m| (m.key.name(), m.act.map(|d| d.name())))
    }

    #[test]
    fn what_a_key_stands_for() {
        let own = |k: &str| Some((k.to_string(), None));
        let act = |k: &str, a: &str| Some((k.to_string(), Some(a.to_string())));
        assert_eq!(stands_for("red", &[]), own("red"));
        assert_eq!(stands_for("red_long", &[]), None, "nothing of its own when held");
        const M: &[(&str, &str)] = &[
            ("red", "zoom"),
            ("green_long", "tv_off"),
            ("KEY_PROG1", "key:app1"),
            ("app1", "info_page:2"),
            ("app1_long", "radio"),
            ("app2", "key:guide"),
            ("app3_long", "key:back"),
            ("app4", "key:yellow"),
            ("yellow", "key:app4"),
        ];
        assert_eq!(stands_for("red", M), act("red", "zoom"));
        assert_eq!(stands_for("green", M), own("green"));
        assert_eq!(stands_for("green_long", M), act("green", "tv_off"));
        // Acting as another key: what that one is assigned to, held too.
        assert_eq!(stands_for("KEY_PROG1", M), act("app1", "info_page:2"));
        assert_eq!(stands_for("KEY_PROG1_long", M), act("app1", "radio"));
        assert_eq!(stands_for("app2", M), own("guide"));
        assert_eq!(stands_for("app2_long", M), None);
        assert_eq!(stands_for("app3_long", M), own("back"));
        // In a circle: an end nevertheless.
        assert!(stands_for("app4", M).unwrap().1.is_none());
        assert_eq!(stands_for("app4_long", M), None);
    }

    #[test]
    fn numbers_that_may_go_on() {
        let n: Vec<u32> = (1..=155).collect();
        assert!(could_go_on("1", &n) && could_go_on("15", &n));
        assert!(!could_go_on("155", &n), "nothing longer");
        assert!(could_go_on("9", &n) && !could_go_on("95", &n));
        assert!(!could_go_on("16", &n), "160 to 169 do not exist");
        assert!(could_go_on("0", &n) && could_go_on("01", &n) && !could_go_on("0155", &n));
        // Eight channels: at once.
        assert!(!could_go_on("5", &(1..=8).collect::<Vec<_>>()));
        assert!(!could_go_on("5", &[]));
    }

    #[test]
    fn keys_wait_for_a_start_unless_they_mean_the_same() {
        let usual = |c: u8| Meaning { key: Key::Cec(c), act: None };
        let act = |a: &str| Meaning { key: Key::Cec(key::SELECT), act: Some(Do::parse(a).unwrap()) };
        // OK is the guide with a channel on, but Play with nothing on.
        assert!(waits_for_start(&usual(key::SELECT), true));
        assert!(waits_for_start(&usual(key::EXIT), true));
        assert!(!waits_for_start(&usual(key::VOLUME_UP), true));
        assert!(!waits_for_start(&usual(key::STOP), false));
        // Steps go on from the channel about to start, but not from a film.
        assert!(!waits_for_start(&usual(key::CHANNEL_UP), true));
        assert!(!waits_for_start(&usual(key::NUMBER_0 + 1), true) && waits_for_start(&usual(key::NUMBER_0 + 1), false));
        assert!(waits_for_start(&usual(key::UP), false));
        // What the user assigned counts.
        assert!(waits_for_start(&act("guide"), true));
        assert!(!waits_for_start(&act("channel_down"), true));
        assert!(!waits_for_start(&act("mute"), false));
        assert!(!waits_for_start(&act("lights"), false));
    }
}
