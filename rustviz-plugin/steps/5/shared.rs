pub fn relay(mut t:super::T, new:super::T) -> super::T {
    t = new;
    let s = t;
    super::through(s)
}

pub fn quiet(t:super::T) {
    let _v = t; // rustviz: skip
}

pub fn hidden(t:super::T) { // rustviz: hide
    let _v = t;
}
