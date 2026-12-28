//! What prmp lays over the picture (or shows in place of the black screen):
//! the TV guide as a list, the illustrated one, teletext, an information
//! page, or photos. One at a time, by its very type.
//!
//! What is open is kept in [`Layers`]. Each has one task that draws it,
//! looks after it (it closes by itself, its picture goes away), and takes it
//! off the picture at the end: opening and closing change what is kept here
//! and wake that task. Opening another page of the same kind leaves the task
//! as it is.

use super::*;
use crate::video::mpv::Mpv;
use std::sync::atomic::Ordering;

/// What is shown.
pub(super) enum Layer {
    /// The TV guide as a list, over the channel playing.
    List(guide_ctl::Open),
    /// The illustrated TV guide.
    Illustrated(Box<guide_page_ctl::Open>),
    /// A teletext page, over the channel playing.
    Teletext(Box<ttx_ctl::Shown>),
    /// An information page.
    Info(info_ctl::Shown),
    /// Photos, on the black screen.
    Photos(Box<photos_ctl::Shown>),
}

/// Which of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    List,
    Illustrated,
    Teletext,
    Info,
    Photos,
}

impl Kind {
    /// The actions that open it: a key with one of them closes it again, or
    /// goes to another page of it.
    pub fn actions(self) -> &'static [&'static str] {
        match self {
            Kind::List | Kind::Illustrated => &["guide", "guide_page"],
            Kind::Teletext => &["teletext"],
            Kind::Info => &["info_page"],
            Kind::Photos => &["photos"],
        }
    }

    /// Whether it covers the whole picture, mpv's cards included.
    pub fn is_page(self) -> bool {
        matches!(self, Kind::Illustrated | Kind::Info | Kind::Photos)
    }

    /// As the log, the API and the keys' actions name it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::List => "guide",
            Kind::Illustrated => "guide_page",
            Kind::Teletext => "teletext",
            Kind::Info => "info_page",
            Kind::Photos => "photos",
        }
    }
}

impl Layer {
    fn kind(&self) -> Kind {
        match self {
            Layer::List(_) => Kind::List,
            Layer::Illustrated(_) => Kind::Illustrated,
            Layer::Teletext(_) => Kind::Teletext,
            Layer::Info(_) => Kind::Info,
            Layer::Photos(_) => Kind::Photos,
        }
    }

    /// The channel's mpv it is drawn into, and ends with.
    fn mpv(&self) -> Option<&Arc<Mpv>> {
        match self {
            Layer::List(o) => Some(&o.mpv),
            Layer::Teletext(s) => Some(&s.mpv),
            _ => None,
        }
    }
}

/// One of them, as [`Player::layer_with`] finds it.
pub(super) trait Lays: Sized {
    fn of(l: &mut Layer) -> Option<&mut Self>;
    fn layer(self) -> Layer;
}

macro_rules! lays {
    ($t:ty, $name:ident, $wrap:expr) => {
        impl Lays for $t {
            fn of(l: &mut Layer) -> Option<&mut Self> {
                match l {
                    Layer::$name(o) => Some(o),
                    _ => None,
                }
            }
            fn layer(self) -> Layer {
                Layer::$name($wrap(self))
            }
        }
    };
}
lays!(guide_ctl::Open, List, std::convert::identity);
lays!(guide_page_ctl::Open, Illustrated, Box::new);
lays!(ttx_ctl::Shown, Teletext, Box::new);
lays!(info_ctl::Shown, Info, std::convert::identity);
lays!(photos_ctl::Shown, Photos, Box::new);

/// A changed volume, a jump or a pause, over a page's lower edge.
#[derive(Clone, PartialEq)]
pub(super) struct Message {
    pub label: String,
    pub text: String,
    pub level: Option<u8>,
    pub until: Instant,
}

/// What each of them has.
pub(super) struct Common {
    /// Counts openings: the task of an earlier one ends.
    id: u64,
    /// The last key.
    pub touched: Instant,
    /// For a page, which covers mpv's own cards.
    pub message: Option<Message>,
}

impl Common {
    /// The message, unless its time is over.
    pub fn message(&mut self) -> Option<Message> {
        if self.message.as_ref().is_some_and(|m| m.until <= Instant::now()) {
            self.message = None;
        }
        self.message.clone()
    }
}

/// What an app or `prmpctl` asks to see over the picture; `kind` is the
/// name of the key action that opens the same.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Show {
    /// The TV guide as a list, at the channel playing or at `channel`, now
    /// or at `at` (Unix seconds).
    Guide { channel: Option<i64>, at: Option<i64> },
    /// The illustrated TV guide.
    GuidePage { channel: Option<i64>, at: Option<i64> },
    /// Teletext: a page (left out: the one shown, else the first), one of
    /// its subpages, on black or over the picture.
    Teletext { page: Option<u16>, sub: Option<u16>, mode: Option<crate::teletext::draw::Mode> },
    /// An information page (from 0), or one item of it in full: one of its
    /// views, and how far that is scrolled or zoomed.
    InfoPage {
        #[serde(default)]
        page: usize,
        item: Option<usize>,
        view: Option<usize>,
        #[serde(default)]
        step: usize,
    },
    /// A slideshow: of an album (its ID) or a folder, from the photo at
    /// `index` or `file` on. With neither, the one shown goes to a photo, by
    /// `step`, stops or goes on; or what was shown last is shown.
    Photos {
        album: Option<String>,
        folder: Option<String>,
        index: Option<usize>,
        file: Option<String>,
        step: Option<i64>,
        paused: Option<bool>,
        shuffle: Option<bool>,
    },
}

/// What is open, and what its task waits for.
#[derive(Default)]
pub(super) struct Layers {
    open: Mutex<Option<(Layer, Common)>>,
    opened: std::sync::atomic::AtomicU64,
    /// Something changed: the task looks at once.
    pub poke: tokio::sync::Notify,
    /// Held by the task of what is shown: the next one waits until it has
    /// taken it off.
    pub running: tokio::sync::Mutex<()>,
}

impl Player {
    /// What is open. A guide or teletext whose channel is gone (stopped,
    /// another one) is forgotten here.
    pub fn layer(&self) -> Option<Kind> {
        let playing = self.guide_target().map(|t| t.1);
        let gone = {
            let mut g = self.layers.open.lock().unwrap();
            let alone = |l: &Layer| l.mpv().is_some_and(|m| !playing.as_ref().is_some_and(|p| Arc::ptr_eq(p, m)));
            match g.as_ref() {
                Some((l, _)) if alone(l) => g.take(),
                l => return l.map(|(l, _)| l.kind()),
            }
        };
        if gone.is_some() {
            self.layer_closed();
        }
        None
    }

    /// Show what is asked for. `force`: also if the TV shows another source.
    pub async fn overlay_show(self: &Arc<Self>, what: Show, force: bool) -> Result<(), PlayerError> {
        match what {
            Show::Guide { channel, at } => self.screen_guide_show(channel, at, force).await,
            Show::GuidePage { channel, at } => self.guide_page_show(channel, at, force).await,
            Show::Teletext { page, sub, mode } => self.teletext_show(page, sub, mode, force).await,
            Show::InfoPage { page, item, view, step } => {
                self.info_show(page, item.map(|i| (i, view, step)), force).await
            }
            Show::Photos { album, folder, index, file, step, paused, shuffle } => {
                use crate::photos::Source;
                let source = album.map(Source::Album).or(folder.map(Source::Folder));
                let change = photos_ctl::Change { index, file, step, paused, shuffle };
                self.photos_show(source, change, force).await
            }
        }
    }

    /// What lies over the picture, for the status: null, or its `kind` and
    /// where in it the TV is.
    pub(super) fn overlay(&self) -> Value {
        let Some(kind) = self.layer() else { return Value::Null };
        let mut v = match kind {
            Kind::List | Kind::Illustrated => json!({}),
            Kind::Teletext => self.teletext_shown(),
            Kind::Info => self.info_shown(),
            Kind::Photos => self.photos_shown(),
        };
        // Closed in between.
        if v.is_object() {
            v["kind"] = json!(kind.name());
        }
        v
    }

    /// Whether a page covers the picture.
    pub(super) fn page_open(&self) -> bool {
        self.layer().is_some_and(Kind::is_page)
    }

    /// Do something with what is open, if it is a `T`.
    pub(super) fn layer_with<T: Lays, R>(&self, f: impl FnOnce(&mut T, &mut Common) -> R) -> Option<R> {
        let mut g = self.layers.open.lock().unwrap();
        let (l, c) = g.as_mut()?;
        Some(f(T::of(l)?, c))
    }

    /// The same for the task of opening `id`; `None`: it is over.
    pub(super) fn layer_of<T: Lays, R>(&self, id: u64, f: impl FnOnce(&mut T, &mut Common) -> R) -> Option<R> {
        self.layer_with(|t: &mut T, c| (c.id == id).then(|| f(t, c))).flatten()
    }

    /// Show `what`, in place of anything else that is open. Returns the
    /// opening's number, for the task that draws it, unless one of its kind
    /// was open: its task goes on with this one.
    pub(super) fn layer_open<T: Lays>(&self, what: T) -> Option<u64> {
        let what = what.layer();
        let kind = what.kind();
        let id = {
            let mut g = self.layers.open.lock().unwrap();
            let same = g.as_ref().filter(|(l, _)| l.kind() == kind).map(|(_, c)| c.id);
            let id = same.unwrap_or_else(|| self.layers.opened.fetch_add(1, Ordering::SeqCst) + 1);
            *g = Some((what, Common { id, touched: Instant::now(), message: None }));
            same.is_none().then_some(id)
        };
        if id.is_some() {
            tracing::info!("on the TV: {}", kind.name());
        }
        self.layers.poke.notify_one();
        self.guide_menu(true);
        self.emit_status();
        id
    }

    /// Close what is open, if anything; its task takes it off the picture.
    pub fn layer_close(&self) {
        let was = self.layers.open.lock().unwrap().take();
        if was.is_some() {
            self.layer_closed();
        }
    }

    /// The same, if it is still opening `id`: for its task.
    pub(super) fn layer_end(&self, id: u64) {
        let was = self.layers.open.lock().unwrap().take_if(|(_, c)| c.id == id);
        if was.is_some() {
            self.layer_closed();
        }
    }

    fn layer_closed(&self) {
        self.layers.poke.notify_one();
        self.guide_menu(false);
        self.idle_from_now();
        self.emit_status();
    }

    /// A key for what is open: it stays open for longer, and its task draws.
    pub(super) fn layer_poke(&self) {
        self.layers.poke.notify_one();
    }

    /// A changed volume and the like while a page is shown: on the page,
    /// which covers mpv's own cards. False: no page is shown.
    pub(super) fn page_message(&self, label: &str, text: &str, level: Option<u8>, ms: u64) -> bool {
        let until = Instant::now() + Duration::from_millis(ms);
        {
            let mut g = self.layers.open.lock().unwrap();
            let Some((_, c)) = g.as_mut().filter(|(l, _)| l.kind().is_page()) else { return false };
            c.message = Some(Message { label: label.into(), text: text.into(), level, until });
        }
        self.layer_poke();
        true
    }

    /// The channel playing, for what is drawn over one (the guide as a
    /// list, teletext); with none, the one watched last starts.
    pub(super) async fn layer_channel(self: &Arc<Self>, force: bool) -> Result<(i64, Arc<Mpv>), PlayerError> {
        if self.guide_target().is_none() {
            self.tv_play(tv_ctl::Pick::Last, force).await?;
        }
        self.guide_target().ok_or_else(|| PlayerError::Video("no channel plays".into()))
    }

    /// Whether remote key `code` means something to what is open.
    pub(super) fn layer_takes(&self, kind: Kind, code: u8) -> bool {
        match kind {
            Kind::List | Kind::Illustrated => guide_ctl::guide_key(code, self.records()).is_some(),
            Kind::Teletext => ttx_ctl::ttx_key(code).is_some(),
            Kind::Info => self.info_takes(code),
            Kind::Photos => self.photos_take(code),
        }
    }

    /// Such a key.
    pub(super) async fn layer_remote(self: &Arc<Self>, kind: Kind, code: u8) {
        match kind {
            Kind::List | Kind::Illustrated => self.guide_remote(code).await,
            Kind::Teletext => self.teletext_remote(code).await,
            Kind::Info => self.info_remote(code),
            Kind::Photos => self.photos_remote(code),
        }
    }

    /// Tell the TV (CEC) that a menu is shown, so it passes the keys on.
    fn guide_menu(&self, on: bool) {
        if let Some(cec) = self.power.cec()
            && let Err(e) = cec.set_menu(on)
        {
            tracing::debug!("CEC menu status: {e}");
        }
    }
}
