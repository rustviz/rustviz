// nfix1 (F3): a reference parameter's borrow continues in the returned value
// only where the signature ties them. rustc witness: the untied results
// outlive the struct / outer reference; the tied ones (elided, 'b, free_tied,
// bound) are E0505 when the struct or x is moved while the result is used.
pub struct Excerpt<'a> {
    pub part: &'a str,
}

impl<'a> Excerpt<'a> {
    pub fn explicit(&self) -> &'a str {
        self.part
    }
    pub fn elided(&self) -> &str {
        self.part
    }
    pub fn tied<'b>(&'b self) -> &'b str {
        self.part
    }
    pub fn sliced(&self) -> &'a str {
        &self.part[1..]
    }
    pub fn mutable(&mut self) -> &'a str {
        self.part
    }
    pub fn wrapped(&self) -> Option<&'a str> {
        Some(self.part)
    }
}

pub fn free<'a>(e: &Excerpt<'a>) -> &'a str {
    e.part
}

pub fn free_tied<'a>(e: &'a Excerpt<'a>) -> &'a str {
    e.part
}

pub fn bound<'a, 'b: 'a>(x: &'b String, y: &'a str) -> &'a str {
    if y.is_empty() { x } else { y }
}

pub fn inner<'a>(x: &&'a str) -> &'a str {
    *x
}

impl<'a> Excerpt<'a> {
    pub fn branch(&self, c: bool) -> &'a str {
        if c { self.part } else { "none" }
    }
    pub fn arm(&self, n: u8) -> &'a str {
        match n {
            0 => self.part,
            _ => "many",
        }
    }
}
