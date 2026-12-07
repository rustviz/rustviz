// nfix1 (Neon red team F3, p23 as written): `&self -> &'a str` returns a
// copy of `self.part`; the caller's borrow of `*self` ends with the call.
// rustc: `excerpt` can be dropped while `extracted` is in use.
pub struct Excerpt<'a> {
    pub part: &'a str,
}

impl<'a> Excerpt<'a> {
    pub fn announce_and_return(&self, announcement: &str) -> &'a str {
        let _ = announcement.len();
        self.part
    }
}

pub fn excerpt_outlives_struct(novel: String) -> usize {
    let first_sentence = novel.split('.').next().unwrap_or("");
    let excerpt = Excerpt { part: first_sentence };
    let note = String::from("reading");
    let extracted = excerpt.announce_and_return(&note);
    drop(note);
    drop(excerpt);
    extracted.len()
}
