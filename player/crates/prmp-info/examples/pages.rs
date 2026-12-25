//! Draws the pages with made-up data into PNG files, to look at them:
//! `cargo run --release -p prmp-info --example pages -- DIRECTORY [en]`.

use prmp_info::Lang;
use prmp_info::page::{Data, Fetched, Item, Page, Spot, Trouble};
use prmp_info::view::{self, Look, Target};

mod sample;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("a directory for the pictures");
    let lang = if args.next().as_deref() == Some("en") { Lang::En } else { Lang::De };
    let look = Look { lang, now: sample::NOW, offset: &|_| 7200 };
    let to = Target { width: 1920, height: 1080, over: false, keys: true };
    let all = sample::all(600);
    let draw = |file: &str, name: &str, l: &[(Item, Data)], spot: Spot, to: Target| {
        let (items, data): (Vec<Item>, Vec<Data>) = l.iter().cloned().unzip();
        let pages = [Page { name: name.into(), items }, Page { name: "Zwei".into(), items: vec![] }];
        let t = std::time::Instant::now();
        let scene = view::page(&pages, &spot, &data, &look, to);
        let a = t.elapsed();
        let t = std::time::Instant::now();
        let c = scene.still();
        println!("{file}: {a:?}, picture {:?}", t.elapsed());
        std::fs::write(format!("{out}/{file}.png"), c.png()).expect("the directory can be written");
    };
    let open = |view: usize, step: usize| Spot { open: Some(0), view, step, ..Spot::default() };
    for (i, (name, views)) in [("wetter", 4), ("fussball", 2), ("tanken", 2), ("autobahn", 2)].into_iter().enumerate() {
        for v in 0..views {
            draw(&format!("{name}{v}"), "Zuhause", &all[i..=i], open(v, 0), to);
        }
    }
    let mut calm = all[0].clone();
    if let Data::Weather { radar, warnings, .. } = &mut calm.1 {
        (*radar, *warnings) = (None, Fetched::new(vec![], sample::NOW));
    }
    draw("wetter-ruhig", "Zuhause", &[calm], open(0, 0), to);
    for n in 2..=4 {
        draw(&format!("seite{n}"), "Zuhause", &all[..n], Spot { focus: Some(1), ..Spot::default() }, to);
    }
    let some = |v: &[usize]| v.iter().map(|i| all[*i].clone()).collect::<Vec<_>>();
    draw("seite3b", "", &some(&[3, 0, 2]), Spot::default(), to);
    draw("seite2b", "Unterwegs", &some(&[2, 3]), Spot::default(), Target { over: true, ..to });
    let mut gone = some(&[0, 1, 2]);
    let none = |t| Fetched { value: None, at: 0, trouble: t };
    gone[0].1 = Data::Weather { weather: none(Some(Trouble::Unreachable)), radar: None, warnings: Fetched::default() };
    gone[1].1 = Data::Football(vec![Fetched::default(); 3]);
    gone[2].1 = Data::Fuel(Fetched { value: None, at: 0, trouble: Some(Trouble::NoKey) });
    draw("fehler", "Zuhause", &gone, Spot::default(), to);
}
