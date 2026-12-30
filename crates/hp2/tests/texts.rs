//! A table of texts taken as one edit.

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use std::sync::Arc;

use common::Game;
use hp2::edits::{self, Of};
use hp2::stage::{self, Stage};
use hp2::text;
use real::{data, disc};

#[test]
fn a_table_is_one_edit_and_another_encoding_is_refused() {
    let Some(from) = data() else { return };
    let g = Game::new();
    for l in text::TABLES {
        let rel = format!("LANGUAGES/FE_{l}.lang");
        g.put(&rel, &disc(&from, &rel));
    }
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let (p, of) = (g.dir.path().join("texts.tsv"), Of::page("Texts"));
    text::export_tsv(&g.data, &p).unwrap();
    let (e, said) = edits::take_texts(&g.data, &p, &of).unwrap();
    assert!(e.is_none() && said.is_empty() && s.is_empty(), "the game's own table changes nothing");

    std::fs::write(&p, "\u{feff}id\tENGLISH\tKLINGON\n10001\tFast Race\tx\n10002\tDare \u{416}\ty\n").unwrap();
    let (e, said) = edits::take_texts(&g.data, &p, &of).unwrap();
    let said: Vec<String> = said.iter().filter(|l| l.bad).map(|l| l.to_string()).collect();
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(e.is_some() && s.edits().len() == 1);
    assert_eq!(edits::text_of(&g.data, "ENGLISH", 10001).unwrap(), "Fast Race");
    assert_eq!(edits::text_of(&g.data, "ENGLISH", 10002).unwrap(), "Challenge");

    std::fs::write(&p, b"id\tENGLISH\n10001\tCaf\xe9\n").unwrap();
    assert_eq!(edits::take_texts(&g.data, &p, &of).err().unwrap().to_string(), "texts.tsv is not a table of texts");
    std::fs::write(&p, "").unwrap();
    assert!(edits::take_texts(&g.data, &p, &of).is_err());
    assert_eq!(edits::text_of(&g.data, "ENGLISH", 10001).unwrap(), "Fast Race");
    stage::use_stage(None);
}
