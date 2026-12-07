// nfix1 (Neon red team, p07 as written): `try_build` moves `self` whole
// in one arm and both fields in the other, so rustc elaborates no drop of
// `self` (and no drop-flag test) on its normal return.
pub struct ReportBuilder {
    title: String,
    tags: Vec<String>,
}

pub struct Report {
    pub title: String,
    pub tags: Vec<String>,
}

impl ReportBuilder {
    pub fn with_tag(mut self, tag: String) -> Self {
        self.tags.push(tag);
        self
    }

    pub fn try_build(self) -> Result<Report, Self> {
        if self.tags.is_empty() {
            Err(self)
        } else {
            Ok(Report {
                title: self.title,
                tags: self.tags,
            })
        }
    }
}

pub fn build_report(title: String, tag: String, attach: bool) -> usize {
    let mut builder = ReportBuilder { title, tags: Vec::new() };
    if attach {
        builder = builder.with_tag(tag);
    }
    match builder.try_build() {
        Ok(rep) => rep.title.len() + rep.tags.len(),
        Err(b) => b.title.len(),
    }
}
