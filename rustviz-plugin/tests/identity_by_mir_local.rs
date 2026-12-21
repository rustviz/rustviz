// S2: sibling bindings and same-spelled callees have different compiler ids.
mod old {
    pub fn replace<'a>(slot: &mut &'a str, value: &'a str) -> &'a str {
        std::mem::replace(slot, value)
    }
}
mod new {
    pub fn replace<'a>(slot: &mut &'a str, value: &'a str) -> &'a str {
        *slot = value;
        value
    }
}

fn main() {
    let text = String::from("new");
    let value = text.as_str();
    {
        let mut slot = "old";
        let result = old::replace(&mut slot, value);
        assert_eq!((result, slot), ("old", "new"));
    }
    {
        let mut slot = "old";
        let result = new::replace(&mut slot, value);
        assert_eq!((result, slot), ("new", "new"));
    }
}
