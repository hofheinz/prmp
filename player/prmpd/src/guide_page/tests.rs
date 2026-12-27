use super::draw::{Pictures, Wanted};
use super::layout::{DayPart, When, entries, head_names, print_time, printed, wrap};
use super::*;
use crate::guide_kind::Kind;
use prmp_info::canvas::Canvas;

/// Friday, 25 December 2026, 00:00 UTC.
const DAY0: i64 = 1_798_156_800;

/// `hhmm` (also beyond 2400) on day `day`.
fn t(day: i64, hhmm: i64) -> i64 {
    DAY0 + day * 86_400 + hhmm / 100 * 3600 + hhmm % 100 * 60
}

fn p(start: i64, stop: i64, title: &str) -> Programme {
    Programme { start, stop, title: title.into(), ..Default::default() }
}

/// Programmes from a list of times and titles, each until the next one.
fn day(day: i64, times: &[(i64, &str)], end: i64) -> Vec<Programme> {
    let ends = times[1..].iter().map(|x| x.0).chain([end]);
    times.iter().zip(ends).map(|((from, title), to)| p(t(day, *from), t(day, to), title)).collect()
}

const LOREM: &str = "Kommissarin Beispiel und ihr Kollege Muster finden im Hafen einen Koffer, der niemandem gehört. \
    Als der Besitzer sich meldet, ist er schon einmal gestorben. Die Spur führt in ein Dorf, in dem alle etwas wissen \
    und keiner etwas sagt. Je tiefer die beiden graben, desto mehr geraten sie selbst in Verdacht.";

/// An evening, a night and a day on eight channels.
fn guide() -> (Vec<Row>, Guide) {
    let names =
        ["Erstes HD", "Zweites HD", "Kultur HD", "Region West HD", "Musik", "Kinder", "Nachrichten", "Region Nord"];
    let rows = (1..).zip(names).map(|(i, n)| Row { id: i, number: i as u32, name: n.into() }).collect();
    let mut one = day(
        0,
        &[
            (1600, "Tagesmagazin"),
            (1615, "Die Tierärzte: Retter mit Herz"),
            (1710, "Brisantes am Nachmittag"),
            (1800, "Quizduell mit Zoë Muster"),
            (1850, "Vorabendserie"),
            (2000, "Nachrichten"),
            (2015, "Tatort: Der Koffer"),
            (2145, "Reportage: Leben am Fluss"),
            (2215, "Nachrichten am Abend"),
            (2245, "Der Spätfilm: Eine lange Reise durch die Nacht"),
        ],
        2430,
    );
    let kinds = [
        Kind::Magazine,
        Kind::Documentary,
        Kind::Magazine,
        Kind::Show,
        Kind::Series,
        Kind::News,
        Kind::Film,
        Kind::Documentary,
        Kind::News,
        Kind::Film,
    ];
    for (p, k) in one.iter_mut().zip(kinds) {
        p.kind = Some(k);
        p.image = Some(format!("https://example.org/{}.jpg", p.start));
        p.desc = Some(LOREM.into());
    }
    (one[6].subtitle, one[6].year, one[6].category) =
        (Some("Spielfilm Deutschland".into()), Some(2024), Some("Krimi".into()));
    (one[4].subtitle, one[4].episode) = (Some("Alte Freunde".into()), Some("15".into()));
    one.extend(day(1, &[(530, "Morgenmagazin"), (900, "Nachrichten"), (905, "Garten und Küche")], 1000));
    let mut two = day(
        0,
        &[
            (1900, "Nachrichten"),
            (1925, "Die Bergretter"),
            (2015, "Ein starkes Team"),
            (2145, "Auslandsmagazin"),
            (2230, "Gespräch am Abend"),
        ],
        2400,
    );
    for p in &mut two {
        (p.kind, p.image, p.desc) =
            (Some(Kind::Series), Some(format!("https://example.org/b{}.jpg", p.start)), Some(LOREM.into()));
    }
    let three = day(0, &[(1830, "Kulturmagazin"), (2020, "Unter Wasser: die Welt der Riffe"), (2150, "Konzert")], 2350);
    let four = day(0, &[(1945, "Aktuelle Stunde"), (2015, "Reise in den Süden"), (2215, "Kabarett")], 2359);
    // Short ones, more than a page has room for.
    let news: Vec<Programme> =
        (0..60).map(|i| p(t(0, 1700) + i * 600, t(0, 1710) + i * 600, "Nachrichten kompakt")).collect();
    let channels = [(1, one), (2, two), (3, three), (4, four), (7, news)].into();
    (rows, Guide { fetched: 1, channels, ..Default::default() })
}

fn page(now: i64) -> Page {
    let (rows, guide) = guide();
    let of = Contents {
        rows,
        guide: Arc::new(guide),
        playing: Some(1),
        planned: Some(vec![]),
        pictures: true,
        lang: Lang::De,
    };
    Page::with(of, None, None, now, Clock::Utc)
}

/// Every picture wanted, as a made-up photo: a sky over hills.
fn photos(p: &Page, scale: f32) -> Pictures {
    let photo = |w: &Wanted| {
        let hue = w.url.bytes().map(u32::from).sum::<u32>() % 90;
        let rgb = (0..w.height).flat_map(|y| {
            (0..w.width).flat_map(move |x| {
                let hill = w.height as f32 * (0.6 + 0.1 * (x as f32 / 40.0 + hue as f32).sin());
                let far = y as f32 / w.height as f32;
                if y as f32 > hill {
                    [40, 70 + hue as u8, 50]
                } else {
                    [90 + hue as u8, (120.0 + 80.0 * far) as u8, 190]
                }
            })
        });
        let mut c = Canvas::from_rgb(&rgb.collect::<Vec<u8>>(), w.width, w.height).unwrap();
        c.round_corners(5.0);
        c
    };
    p.wanted(scale).into_iter().map(|w| (w.clone(), Some(Arc::new(photo(&w))))).collect()
}

fn title(p: &Page) -> &str {
    p.programme().map_or("", |p| p.title.as_str())
}

#[test]
fn parts_of_the_day() {
    let c = Clock::Utc;
    let at = |t| When::at(t, c);
    let part = |t| at(t).part;
    assert_eq!(at(t(0, 500)), When { day: t(0, 500), part: DayPart::Early });
    assert_eq!(
        [part(t(0, 859)), part(t(0, 900)), part(t(0, 1659))],
        [DayPart::Early, DayPart::Morning, DayPart::Afternoon]
    );
    assert_eq!(
        [part(t(0, 2004)), part(t(0, 2005)), part(t(0, 2155))],
        [DayPart::EarlyEvening, DayPart::Prime, DayPart::Late]
    );
    // The TV day goes on after midnight.
    assert_eq!(at(t(1, 30)), When { day: t(0, 500), part: DayPart::Night });
    assert_eq!(at(t(1, 459)).end(c), t(1, 500));
    let night = at(t(1, 30));
    assert_eq!((night.start(c), night.turn(true, c)), (t(1, 0), at(t(1, 500))));
    assert_eq!(at(t(1, 500)).turn(false, c), night);
    assert_eq!(at(t(0, 2100)).days_later(2, c), at(t(2, 2100)));
    let all: Vec<When> = std::iter::successors(Some(at(t(0, 500))), |w| Some(w.turn(true, c))).take(8).collect();
    assert!(all.is_sorted() && all.windows(2).all(|w| w[0].end(c) == w[1].start(c)));
}

#[test]
fn what_is_on_a_page() {
    let (_, g) = guide();
    let of = |channel: i64, at: i64| {
        let l = &g.channels[&channel];
        let list = entries(l, When::at(at, Clock::Utc), Clock::Utc);
        list.iter().map(|e| format!("{}{}", if e.continued { "… " } else { "" }, l[e.index].title)).collect::<Vec<_>>()
    };
    assert_eq!(of(1, t(0, 2015)), ["Tatort: Der Koffer", "Reportage: Leben am Fluss"]);
    // What still runs for a while is named; what ends soon is not.
    assert_eq!(of(3, t(0, 2200)), ["… Konzert"]);
    assert_eq!(of(1, t(0, 1700))[0], "Brisantes am Nachmittag");
}

#[test]
fn page_of_the_evening() {
    let p = page(t(0, 2030));
    assert_eq!((p.layout.when.part, p.layout.columns.len()), (DayPart::Prime, 6));
    assert_eq!(p.layout.columns[0].name, "Erstes");
    let main = &p.layout.columns[0].cells[0];
    assert!(main.main && main.picture > 150.0);
    let all: Vec<&str> = main.texts.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(all[..4], ["FILM", "20.15", "Tatort: Der", "Koffer"]);
    assert!(
        all[4].starts_with("Spielfilm Deutschland · 2024") && all.contains(&"Kommissarin Beispiel und ihr"),
        "{all:?}"
    );
    // Everything stays within its column and the page, and below the one
    // before.
    for w in 0..3 {
        let mut p = p.clone();
        p.key([Key::Up, Key::Down, Key::Right][w], t(0, 2030));
        for c in &p.layout.columns {
            for (i, x) in c.cells.iter().enumerate() {
                assert!(x.y + x.h <= look::ROOM + 0.1, "{}: {x:?}", c.name);
                assert!(i == 0 || c.cells[i - 1].y + c.cells[i - 1].h <= x.y, "{}: {x:?}", c.name);
                for t in &x.texts {
                    let end = t.x + t.style.width(&t.text);
                    assert!(end <= p.layout.width - look::PAD_START - look::PAD_END + 0.5, "{t:?}");
                    assert!(t.y > 0.0 && t.y < x.h, "{t:?}");
                }
            }
        }
    }
    // More than there is room for.
    let mut p = page(t(0, 1800));
    p.key(Key::Right, t(0, 1800));
    assert_eq!((p.layout.first, p.layout.columns.len()), (6, 2));
    let news = &p.layout.columns[0];
    assert_eq!((news.cells.len() + news.left, news.left > 0 || news.cells.len() == 19), (19, true));
}

#[test]
fn leafing() {
    let now = t(0, 2030);
    let mut p = page(now);
    let at = |p: &Page| (p.layout.when.part, p.layout.first);
    assert_eq!(p.key(Key::Right, now), Outcome::Redraw);
    assert_eq!(at(&p), (DayPart::Prime, 6));
    p.key(Key::Right, now);
    assert_eq!(at(&p), (DayPart::Prime, 0), "around");
    p.key(Key::PageDown, now);
    assert_eq!(at(&p), (DayPart::Prime, 6), "the channel keys too");
    p.key(Key::PageUp, now);
    p.key(Key::Down, now);
    p.key(Key::Down, now);
    assert_eq!(at(&p), (DayPart::Night, 0));
    p.key(Key::Down, now);
    assert_eq!(p.layout.when, When::at(t(1, 600), Clock::Utc), "the next day");
    p.key(Key::Down, now);
    // The guide ends at ten.
    assert_eq!(p.key(Key::Down, now), Outcome::Nothing);
    assert_eq!(p.layout.when, When::at(t(1, 900), Clock::Utc));
    assert_eq!(p.key(Key::DayForward, now), Outcome::Nothing);
    // Nothing known of that day's evening: tonight.
    assert_eq!(p.key(Key::Evening, now), Outcome::Redraw);
    assert_eq!(p.layout.when, When::at(now, Clock::Utc));
    p.key(Key::Down, now);
    p.key(Key::Down, now);
    p.key(Key::Evening, now);
    assert_eq!(p.layout.when, When::at(now, Clock::Utc));
    // Back leads to now first.
    p.key(Key::Up, now);
    assert_eq!((p.key(Key::Back, now), at(&p)), (Outcome::Redraw, (DayPart::Prime, 0)));
    assert_eq!(p.key(Key::Back, now), Outcome::Close);
    // To the list, at the channel playing or the first one.
    assert_eq!(p.key(Key::Channel, now), Outcome::List(1, None));
    p.key(Key::Right, now);
    p.key(Key::Up, now);
    assert_eq!(p.key(Key::Channel, now), Outcome::List(7, Some(t(0, 1700))));
    // Opened there from the list.
    let q = Page::with(p.of.clone(), Some(8), Some(t(0, 2300)), now, Clock::Utc);
    assert_eq!(at(&q), (DayPart::Late, 6));
}

#[test]
fn choosing() {
    let now = t(0, 2030);
    let mut p = page(now);
    p.key(Key::Ok, now);
    assert_eq!(title(&p), "Tatort: Der Koffer");
    p.key(Key::Down, now);
    assert_eq!(title(&p), "Reportage: Leben am Fluss");
    // Across at the same time, and back again.
    p.key(Key::Right, now);
    assert_eq!(title(&p), "Auslandsmagazin");
    p.key(Key::Left, now);
    assert_eq!(title(&p), "Reportage: Leben am Fluss");
    // Past the page's end: the next part of the day.
    p.key(Key::Down, now);
    assert_eq!((title(&p), p.layout.when.part), ("Nachrichten am Abend", DayPart::Late));
    p.key(Key::Up, now);
    assert_eq!((title(&p), p.layout.when.part), ("Reportage: Leben am Fluss", DayPart::Prime));
    // Channels without programmes are passed over, to the next page and
    // around it.
    p.key(Key::Up, now);
    for want in ["Ein starkes Team", "Unter Wasser: die Welt der Riffe", "Reise in den Süden", "Nachrichten kompakt"] {
        p.key(Key::Right, now);
        assert_eq!(title(&p), want);
    }
    assert_eq!((p.layout.first, p.chosen().map(|c| c.channel)), (6, Some(7)));
    p.key(Key::Right, now);
    assert_eq!((p.layout.first, p.chosen().map(|c| c.channel)), (0, Some(1)));
    // At the guide's end nothing moves.
    let mut p = page(now);
    p.key(Key::Ok, now);
    let end = (0..40).find(|_| p.key(Key::Down, now) == Outcome::Nothing);
    assert_eq!((end.is_some(), title(&p)), (true, "Garten und Küche"));
    let start = (0..40).find(|_| p.key(Key::Up, now) == Outcome::Nothing);
    assert_eq!((start.is_some(), title(&p)), (true, "Tagesmagazin"));
    // Another time with a programme chosen keeps one chosen.
    p.key(Key::Evening, now);
    assert_eq!((p.layout.when.part, p.chosen().is_some()), (DayPart::Prime, true));
    assert_eq!(p.key(Key::Channel, now), Outcome::List(1, None));
    p.key(Key::Back, now);
    assert_eq!(p.chosen(), None);
}

#[test]
fn details_and_buttons() {
    let now = t(0, 2030);
    let mut p = page(now);
    p.key(Key::Ok, now);
    p.key(Key::Ok, now);
    // On now: OK watches; one to the right it records the rest.
    assert_eq!(p.details(), Some(Details { line: 0, button: 0 }));
    assert_eq!(p.key(Key::Ok, now), Outcome::Switch(1));
    p.key(Key::Right, now);
    assert_eq!(p.key(Key::Ok, now), Outcome::Record);
    // Past the last button: the next programme, the same button; the one
    // after it on another page.
    p.key(Key::Right, now);
    assert_eq!((title(&p), p.details()), ("Reportage: Leben am Fluss", Some(Details { line: 0, button: 1 })));
    p.key(Key::Right, now);
    assert_eq!((title(&p), p.layout.when.part), ("Nachrichten am Abend", DayPart::Late));
    for _ in 0..4 {
        p.key(Key::Left, now);
    }
    assert_eq!((title(&p), p.details().unwrap().button), ("Nachrichten", 0), "over: nothing to record");
    p.key(Key::Right, now);
    assert_eq!(title(&p), "Tatort: Der Koffer");
    assert_eq!(p.key(Key::Record, now), Outcome::Record);
    // The text scrolls if it is long.
    assert_eq!(p.key(Key::Down, now), Outcome::Nothing);
    let mut of = p.of.clone();
    let mut g = Guide::clone(&of.guide);
    g.channels.get_mut(&1).unwrap()[6].desc = Some([LOREM; 6].join("\n\n"));
    of.guide = Arc::new(g);
    p.refresh(of);
    assert_eq!((title(&p), p.details().is_some()), ("Tatort: Der Koffer", true), "it stays through an update");
    let d = p.detail(p.programme().unwrap());
    assert!(d.last() > 10 && d.rows > 8);
    p.key(Key::PageDown, now);
    p.key(Key::Down, now);
    assert_eq!(p.details().unwrap().line, d.rows);
    p.key(Key::Back, now);
    assert_eq!((p.details(), title(&p)), (None, "Tatort: Der Koffer"));
    // A player that does not record has one button.
    p.of.planned = None;
    p.key(Key::Down, now);
    p.key(Key::Info, now);
    assert_eq!((p.buttons(now).len(), p.details().unwrap().button), (1, 0));
}

/// The details also pass through what a page has no room for.
#[test]
fn programmes_left_out() {
    let now = t(0, 1800);
    let mut of = page(now).of.clone();
    let mut g = Guide::clone(&of.guide);
    let clip = |i: i64| {
        p(t(0, 1700) + i * 180, t(0, 1700) + i * 180 + 180, &format!("Kurzfilm Nummer {i} aus der langen Reihe"))
    };
    let film = p(clip(60).stop, t(0, 2200), "Ein Film");
    g.channels.insert(1, (0..61).map(clip).chain([film]).collect());
    of.guide = Arc::new(g);
    let mut p = Page::with(of, None, None, now, Clock::Utc);
    let first = &p.layout.columns[0];
    assert!(first.left > 20, "{}", first.left);
    p.key(Key::Ok, now);
    let from = p.chosen().unwrap().start;
    p.key(Key::Ok, now);
    let mut out = 0;
    for i in 1..=20 {
        // Over the button "Record" first.
        while p.key(Key::Right, now) == Outcome::Redraw && p.chosen().unwrap().start < from + i * 180 {}
        assert_eq!(p.chosen().unwrap().start, from + i * 180);
        p.paint(&p.base(&Pictures::new(), now, 960, 540), &Pictures::new(), now);
        out += i32::from(p.cell().is_none());
    }
    assert!(out > 0, "all of them have a place on the page");
    // Back on the page, the keys go on from there.
    while p.cell().is_some() {
        p.key(Key::Right, now);
    }
    p.key(Key::Back, now);
    let at = p.chosen().unwrap().start;
    for k in [Key::Down, Key::Up, Key::Right] {
        let mut p = p.clone();
        p.paint(&p.base(&Pictures::new(), now, 960, 540), &Pictures::new(), now);
        assert_eq!(p.key(k, now), Outcome::Redraw, "{k:?}");
        assert!(p.cell().is_some(), "{k:?}");
        let to = p.chosen().unwrap().start;
        assert!(if k == Key::Down { to > at } else { k == Key::Right || to < at }, "{k:?}: {at} → {to}");
    }
}

#[test]
fn updates_and_empty_guides() {
    let now = t(0, 2030);
    let mut p = page(now);
    p.key(Key::Ok, now);
    let set = p.version();
    p.refresh(p.of.clone());
    assert_eq!(p.version(), set, "nothing new");
    // Its programme begins later now.
    let mut of = p.of.clone();
    let mut g = Guide::clone(&of.guide);
    let l = g.channels.get_mut(&1).unwrap();
    (l[5].stop, l[6].start) = (t(0, 2020), t(0, 2020));
    of.guide = Arc::new(g);
    p.refresh(of);
    assert_ne!(p.version(), set);
    assert!(p.chosen().is_none_or(|_| p.programme().is_some()));
    // The channels before it go: it stays.
    p.key(Key::Back, now);
    p.key(Key::Right, now);
    let mut of = p.of.clone();
    of.rows.remove(0);
    p.refresh(of);
    assert_eq!(p.layout.first, 0, "the seventh channel is the sixth now");
    // Without any programmes, or channels.
    let none = Contents { rows: p.of.rows.clone(), pictures: true, ..Default::default() };
    let mut p = Page::with(none, None, None, now, Clock::Utc);
    for k in [Key::Ok, Key::Down, Key::Info, Key::Record, Key::Evening] {
        assert_eq!(p.key(k, now), Outcome::Nothing, "{k:?}");
    }
    assert_eq!(p.key(Key::Back, now), Outcome::Close);
    p.paint(&p.base(&Pictures::new(), now, 960, 540), &Pictures::new(), now);
    let mut p = Page::with(Contents::default(), None, None, now, Clock::Utc);
    p.paint(&p.base(&Pictures::new(), now, 960, 540), &Pictures::new(), now);
    assert_eq!([p.key(Key::Right, now), p.key(Key::Ok, now)], [Outcome::Nothing, Outcome::Close]);
}

#[test]
fn pictures() {
    let now = t(0, 2030);
    let mut p = page(now);
    let wanted = p.wanted(1.0);
    assert!(wanted.len() >= 3 && wanted.iter().all(|w| w.width == 280), "{wanted:?}");
    assert_eq!(wanted[0].height, 196, "the main programme's is higher");
    assert_eq!(p.wanted(2.0)[0].width, 560);
    // One that arrives later ends in the same picture.
    let photos = photos(&p, 0.5);
    let all = p.base(&photos, now, 960, 540);
    let mut later = p.base(&Pictures::new(), now, 960, 540);
    assert_ne!(all.data(), later.data());
    for (w, i) in &photos {
        p.add_picture(&mut later, w, i.as_ref().unwrap(), now);
    }
    assert!(all.data() == later.data());
    // The details' own comes first.
    p.key(Key::Ok, now);
    p.key(Key::Ok, now);
    assert_eq!(p.wanted(1.0)[0].width, 500);
    p.of.pictures = false;
    assert!(p.wanted(1.0).is_empty());
}

#[test]
fn printing() {
    let c = Clock::Utc;
    assert_eq!(print_time(t(0, 905), c, Lang::De), "9.05");
    assert_eq!(print_time(t(0, 2015), c, Lang::En), "20:15");
    let of = |p: &Programme| printed(p, c, Lang::De);
    let base = p(t(0, 2015), t(0, 2145), "Film");
    let intro = Programme { desc: Some("Spielfilm Deutschland 2022 +++ Ein\nKoffer.".into()), ..base.clone() };
    assert_eq!(of(&intro), (vec!["Spielfilm Deutschland 2022".into()], Some("Ein Koffer.".into())));
    let dated = |s: &str| of(&Programme { subtitle: Some(s.into()), ..base.clone() }).0;
    for s in ["Sendung vom 24.12.2026", "24.12.26", "2026-12-24", "vom 1. 2. 2026"] {
        assert_eq!(dated(s), Vec::<String>::new(), "{s}");
    }
    for s in ["Die Nacht vom 24.12.2026 auf den 25.12.2026", "Folge 12", "1984", "Der 24.12.2026"] {
        assert_eq!(dated(s).len(), usize::from(s != "Der 24.12.2026"), "{s}");
    }
    let film = Programme { year: Some(2026), kind: Some(Kind::Film), ..base.clone() };
    assert_eq!(of(&film).0, ["2026"]);
    let series = Programme { kind: Some(Kind::Series), episode: Some("15".into()), ..film.clone() };
    assert_eq!(of(&series).0, ["Folge 15"], "made this year: nothing to say");
    let old = Programme { year: Some(1999), episode: Some("S1999 E3".into()), ..series };
    assert_eq!(of(&old).0, ["1999"]);
    let row = |n: &str| Row { id: 0, number: 0, name: n.into() };
    let names = head_names(&["Erstes HD", "Kultur", "Kultur HD", "Sport UHD", "HD"].map(row));
    assert_eq!(names, ["Erstes", "Kultur", "Kultur HD", "Sport", "HD"]);
}

#[test]
fn lines() {
    let s = look::TEXT;
    let w = |t: &str, width: f32, indent: f32, max: usize| wrap(t, &s, width, indent, max);
    let all = w(LOREM, 280.0, 0.0, 99);
    assert_eq!(all.join(" "), LOREM);
    assert!(all.iter().all(|l| s.width(l) <= 280.0));
    let some = w(LOREM, 280.0, 0.0, 3);
    assert_eq!((some.len(), some[..2] == all[..2]), (3, true));
    let last = some[2].strip_suffix(" …").unwrap();
    assert!(all[2].starts_with(last), "whole words: {last}");
    // The first line begins further in; a hyphen may end a line; a word
    // longer than a line is broken.
    assert!(w(LOREM, 280.0, 100.0, 99)[0].len() < all[0].len());
    assert_eq!(w("Baden-Württemberg-Magazin", 170.0, 0.0, 9), ["Baden-", "Württemberg-", "Magazin"]);
    let long = w("Donaudampfschifffahrtsgesellschaftskapitän", 120.0, 0.0, 9);
    assert!(long.len() > 2 && long.concat() == "Donaudampfschifffahrtsgesellschaftskapitän");
    assert_eq!(w("", 100.0, 0.0, 3), Vec::<String>::new());
}

/// Writes the guide's views as pictures into `PRMP_CARD_DIR`, to look at.
#[test]
#[ignore]
fn dump_guide_page() {
    let Ok(dir) = std::env::var("PRMP_CARD_DIR") else { return };
    let now = t(0, 2030);
    let save = |name: &str, p: &Page, (w, h): (u32, u32)| {
        let photos = photos(p, h as f32 / look::HEIGHT);
        let begun = std::time::Instant::now();
        let base = p.base(&photos, now, w, h);
        let one = begun.elapsed();
        let c = p.paint(&base, &photos, now);
        println!("{name}: {} ms, then {} ms", one.as_millis(), (begun.elapsed() - one).as_millis());
        std::fs::write(format!("{dir}/page-{name}.png"), c.png()).unwrap();
    };
    let hd = (1920, 1080);
    let mut s = page(now);
    s.of.planned = Some(vec![
        Planned {
            id: 1,
            channel: 1,
            title: "Tatort: Der Koffer".into(),
            start: t(0, 2015),
            stop: t(0, 2145),
            running: true,
        },
        Planned {
            id: 2,
            channel: 2,
            title: "Auslandsmagazin".into(),
            start: t(0, 2145),
            stop: t(0, 2230),
            running: false,
        },
    ]);
    save("1-prime", &s, hd);
    s.key(Key::Ok, now);
    save("2-chosen", &s, hd);
    s.key(Key::Ok, now);
    save("3-details", &s, hd);
    s.key(Key::Right, now);
    s.key(Key::Right, now);
    save("4-next", &s, hd);
    s.key(Key::Back, now);
    s.key(Key::Back, now);
    s.key(Key::Up, now);
    save("5-early-evening", &s, hd);
    s.key(Key::Right, now);
    save("6-channels", &s, hd);
    s.resize(1440.0);
    save("7-narrow", &s, (960, 720));
}

/// The colour keys are the same colours in both guides.
#[test]
fn one_set_of_key_colours() {
    let of = |ass: &str| ass.as_bytes().chunks(2).rev().map(|c| std::str::from_utf8(c).unwrap()).collect::<String>();
    use super::draw::{BLUE, GREEN, RED};
    for (ass, hex) in [(crate::ass::RED, RED), (crate::ass::GREEN, GREEN), (crate::ass::BLUE, BLUE)] {
        assert_eq!(of(ass), format!("{hex:06X}"));
    }
}

/// Another day or evening from the details: those of what is on then.
#[test]
fn far_keys_in_the_details() {
    let now = t(0, 1630);
    let mut p = page(now);
    p.key(Key::Ok, now);
    p.key(Key::Ok, now);
    assert_eq!(title(&p), "Die Tierärzte: Retter mit Herz");
    assert_eq!(p.key(Key::Evening, now), Outcome::Redraw);
    assert_eq!((title(&p), p.details().is_some()), ("Tatort: Der Koffer", true));
    // Nothing is known of the day before: it stays as it is.
    let before = p.chosen();
    p.key(Key::DayBack, now);
    p.key(Key::DayBack, now);
    assert!(p.details().is_some() && p.chosen() == before, "{:?}", p.chosen());
}
