//! Draws every view with full, empty and odd data in several sizes.

use prmp_info::Lang;
use prmp_info::page::{Data, Fetched, Item, Key, Moved, Page, Spot, Trouble, steps, views};
use prmp_info::view::{self, Look, Target};

#[path = "../examples/sample/mod.rs"]
mod sample;

const NOW: i64 = sample::NOW;

fn pages(l: &[(Item, Data)]) -> (Vec<Page>, Vec<Data>) {
    let (items, data) = l.iter().cloned().unzip();
    (vec![Page { name: "Test".into(), items }, Page::default()], data)
}

#[test]
fn every_view_can_be_drawn_in_every_size() {
    let all = sample::all(120);
    let look = Look { lang: Lang::En, now: NOW, offset: &|_| 7200 };
    for (width, height) in [(960, 540), (720, 576), (400, 640)] {
        let to = Target { width, height, over: false, keys: true };
        for one in &all {
            let (p, d) = pages(std::slice::from_ref(one));
            for view in 0..views(&one.0, &one.1, Lang::En).len() {
                for step in 0..steps(&one.0, &one.1, view) {
                    let spot = Spot { open: Some(0), view, step, ..Spot::default() };
                    let s = view::page(&p, &spot, &d, &look, to);
                    let c = s.frame(400);
                    assert_eq!(c.size(), (width, height));
                    // Nothing shines through where no video is behind.
                    assert!(c.data().iter().skip(3).step_by(4).all(|a| *a == 255));
                }
            }
        }
        for n in 0..=4 {
            let (p, d) = pages(&all[..n]);
            view::page(&p, &Spot::default(), &d, &look, Target { over: true, ..to }).still();
        }
    }
}

#[test]
fn missing_and_broken_data_draw_a_page_too() {
    let full = sample::all(120);
    let empty: Vec<(Item, Data)> = full
        .iter()
        .map(|(i, d)| {
            let d = match d {
                Data::Weather { weather, .. } => {
                    let mut w = weather.value.as_deref().unwrap().clone();
                    (w.now, w.hours, w.days) = (None, vec![], vec![]);
                    Data::Weather {
                        weather: Fetched::new(w, NOW),
                        radar: Some(Fetched::default()),
                        warnings: Fetched::default(),
                    }
                }
                Data::Football(l) => Data::Football(l.iter().map(|_| Fetched::new(Default::default(), NOW)).collect()),
                Data::Fuel(_) => Data::Fuel(Fetched::new(vec![], NOW)),
                Data::Traffic(_) => Data::Traffic(Fetched::new(vec![], NOW)),
            };
            (i.clone(), d)
        })
        .collect();
    let gone: Vec<(Item, Data)> = full
        .iter()
        .map(|(i, d)| {
            let d = match d {
                Data::Weather { .. } => Data::Weather {
                    weather: Fetched::default(),
                    radar: Some(Fetched::default()),
                    warnings: Fetched::default(),
                },
                Data::Football(l) => Data::Football(l.iter().map(|_| Fetched::default()).collect()),
                Data::Fuel(_) => Data::Fuel(Fetched { trouble: Some(Trouble::NoKey), ..Fetched::default() }),
                Data::Traffic(_) => Data::Traffic(Fetched::default()),
            };
            (i.clone(), d)
        })
        .collect();
    let look = Look { lang: Lang::De, now: NOW + 40 * 86_400, offset: &|_| -3600 };
    let to = Target { width: 640, height: 360, over: false, keys: false };
    for set in [&full, &empty, &gone] {
        let (p, d) = pages(set);
        view::page(&p, &Spot::default(), &d, &look, to).still();
        for (i, one) in set.iter().enumerate() {
            for view in 0..=views(&one.0, &one.1, Lang::De).len() {
                let spot = Spot { open: Some(i), view, step: 3, ..Spot::default() };
                view::page(&p, &spot, &d, &look, to).still();
            }
        }
    }
}

#[test]
fn every_view_is_reached_with_the_keys() {
    let all = sample::all(120);
    let (p, d) = pages(&all);
    let mut s = Spot::page(0, &p);
    s.key(Key::Ok, &p, &d, Lang::De);
    let mut seen = vec![s.view];
    while s.key(Key::Right, &p, &d, Lang::De) == Moved::Yes && s.view != seen[0] {
        seen.push(s.view);
    }
    assert_eq!(seen, [0, 1, 2, 3]);
    // The radar has three sizes.
    (s.view, s.step) = (2, 0);
    let mut n = 1;
    while s.key(Key::Down, &p, &d, Lang::De) == Moved::Yes {
        n += 1;
    }
    assert_eq!(n, view::weather::ZOOMS.len());
}
