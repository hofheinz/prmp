//! Information pages: weather, football, fuel prices and motorways, drawn
//! as pictures for a TV.
//!
//! This crate knows no network and no screen. [`weather`], [`football`],
//! [`fuel`] and [`traffic`] name the addresses of the providers and read
//! their answers; [`page`] has the pages' settings and moves through them
//! with the arrow keys; [`view::page`] draws one, the same for a TV with a
//! video running, for a black screen and for the app. The letters
//! ([`font`]) and the base map ([`map`]) are part of the crate; see
//! `data/README.md` for where they come from.

#![warn(missing_docs)]

pub mod canvas;
pub mod font;
pub mod football;
pub mod fuel;
pub mod icons;
pub mod map;
pub mod page;
pub mod teletext;
pub mod text;
pub mod theme;
pub mod traffic;
pub mod view;
pub mod weather;

/// The language of the texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// English.
    En,
    /// German.
    De,
}
