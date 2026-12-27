//! What prmp lays over the picture (or shows in place of the black screen):
//! the TV guide as a list, the illustrated one, teletext, or an information
//! page. One at a time, by its very type (0.8.58; before, each kept for
//! itself whether it was open and closed the others by hand).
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
}

/// Which of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    List,
    Illustrated,
    Teletext,
    Info,
}

impl Kind {
    /// The actions that open it: a key with one of them closes it again, or
    /// goes to another page of it.
    pub fn actions(self) -> &'static [&'static str] {
        match self {
            Kind::List | Kind::Illustrated => &["guide", "guide_page"],
            Kind::Teletext => &["teletext"],
            Kind::Info => &["info_page"],
        }
    }

    /// Whether it covers the whole picture, mpv's cards included.
    pub fn is_page(self) -> bool {
        matches!(self, Kind::Illustrated | Kind::Info)
    }

    /// As the log and the API name it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::List => "list",
            Kind::Illustrated => "illustrated",
            Kind::Teletext => "teletext",
            Kind::Info => "info",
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

/// One of the four, as [`Player::layer_with`] finds it.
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
        if let Some((l, _)) = gone {
            self.layer_closed(l.kind());
        }
        None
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
        let (id, before) = {
            let mut g = self.layers.open.lock().unwrap();
            let before = g.as_ref().map(|(l, c)| (l.kind(), c.id));
            let same = before.filter(|(k, _)| *k == kind);
            let id = same.map_or_else(|| self.layers.opened.fetch_add(1, Ordering::SeqCst) + 1, |s| s.1);
            *g = Some((what, Common { id, touched: Instant::now(), message: None }));
            (same.is_none().then_some(id), before)
        };
        if id.is_some() {
            tracing::info!("on the TV: {}", kind.name());
        }
        self.layers.poke.notify_one();
        self.guide_menu(true);
        self.layer_events(kind, before.map(|b| b.0));
        id
    }

    /// Close what is open, if anything; its task takes it off the picture.
    pub fn layer_close(&self) {
        let was = self.layers.open.lock().unwrap().take();
        if let Some((l, _)) = was {
            self.layer_closed(l.kind());
        }
    }

    /// The same, if it is still opening `id`: for its task.
    pub(super) fn layer_end(&self, id: u64) {
        let was = self.layers.open.lock().unwrap().take_if(|(_, c)| c.id == id);
        if let Some((l, _)) = was {
            self.layer_closed(l.kind());
        }
    }

    fn layer_closed(&self, kind: Kind) {
        self.layers.poke.notify_one();
        self.guide_menu(false);
        self.idle_from_now();
        self.layer_events(kind, None);
    }

    /// Tell the apps what is open now.
    fn layer_events(&self, kind: Kind, before: Option<Kind>) {
        if kind == Kind::Teletext || before == Some(Kind::Teletext) {
            self.teletext_event();
        }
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
    pub(super) async fn layer_channel(self: &Arc<Self>) -> Result<(i64, Arc<Mpv>), PlayerError> {
        if self.guide_target().is_none() {
            self.tv_play(tv_ctl::Pick::Last, true).await?;
        }
        self.guide_target().ok_or_else(|| PlayerError::Video("no channel plays".into()))
    }

    /// Whether remote key `code` means something to what is open.
    pub(super) fn layer_takes(&self, kind: Kind, code: u8) -> bool {
        match kind {
            Kind::List | Kind::Illustrated => guide_ctl::guide_key(code, self.records()).is_some(),
            Kind::Teletext => ttx_ctl::ttx_key(code).is_some(),
            Kind::Info => self.info_takes(code),
        }
    }

    /// Such a key.
    pub(super) async fn layer_remote(self: &Arc<Self>, kind: Kind, code: u8) {
        match kind {
            Kind::List | Kind::Illustrated => self.guide_remote(code).await,
            Kind::Teletext => self.teletext_remote(code).await,
            Kind::Info => self.info_remote(code),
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
