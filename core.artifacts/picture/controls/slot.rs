fn direct<'a>(mut r: &'a mut String, from: &'a mut String) {
    r.clear();
    r = from;
    r.clear();
}

fn through_slot<'a>(r: &mut &'a mut String, from: &'a mut String) {
    r.clear();
    *r = from;
    r.clear();
}

fn main() {}
