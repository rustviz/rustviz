// nfix1: moved whole on one path and field by field on the other, a place
// gets no drop and no flag test.
pub struct Builder {
    pub title: String,
    pub tags: Vec<String>,
}

pub struct Report {
    pub title: String,
    pub tags: Vec<String>,
}

pub struct Three {
    pub a: String,
    pub b: String,
    pub c: String,
}

impl Builder {
    pub fn try_build(self) -> Result<Report, Self> {
        if self.tags.is_empty() {
            Err(self)
        } else {
            Ok(Report { title: self.title, tags: self.tags })
        }
    }
}

pub fn tuple_parts(t: (String, String), c: bool) -> Vec<String> {
    if c {
        vec![t.0, t.1]
    } else {
        let whole = t;
        vec![whole.1]
    }
}
