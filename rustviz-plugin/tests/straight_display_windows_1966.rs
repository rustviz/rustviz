fn consume(_: String) {}

fn owner_window() {
    let text = String::new();
    consume(text);
}

fn reference_window() {
    let mut value = 7;
    let r = &value;
    let read = *r;
    value += read;
    let _ = value;
}

fn successive_owner_windows() {
    let mut text = String::new();
    consume(text); text = String::new();
    consume(text);
}

fn successive_reference_windows() {
    let mut first = 1;
    let mut second = 2;
    let mut r = &first;
    let read = *r;
    first += read;
    r = &second;
    let read = *r;
    second += read;
    let _ = (first, second);
}

fn lender_windows() {
    let mut value = 7;
    let shared = &value;
    let read = *shared;
    value += read;
    let unique = &mut value;
    *unique += 1;
    let _ = value;
}

fn see(_: &String) {}

fn temporary_window() {
    let r = &String::new();
    see(r);
}

fn chained_reference_windows() {
    let value = 7;
    let a = &value;
    let b = &a;
    let c = &b;
    println!("{} {} {}", *a, **b, ***c);
}

struct Holder<'a> {
    r: &'a String,
}

fn projected_copy_windows() {
    let value = String::new();
    let r = &value;
    let h = Holder { r };
    see(h.r);
}

fn projected_copy_arm_windows(take_arm: bool) {
    let value = String::new();
    let first = Holder { r: &value };
    if take_arm {
        let copy = Holder { r: first.r };
        see(copy.r);
    }
}

fn projected_aggregate_move_windows() {
    let value = String::new();
    let first = Holder { r: &value };
    let second = first;
    see(second.r);
}

fn consume_holder(_: Holder<'_>) {}

fn projected_copy_into_call_windows(take_arm: bool) {
    let value = String::new();
    let first = Holder { r: &value };
    if take_arm {
        see(first.r);
    } else {
        let copy = Holder { r: first.r };
        consume_holder(copy);
    }
}

fn pair() -> (String, String) {
    (String::from("taken"), String::from("remaining"))
}

fn partial_temporary_window() {
    match pair() {
        (taken, _) => consume(taken),
    }
}

fn optional_pair(keep: bool) -> Option<(String, String)> {
    keep.then(pair)
}

fn conditional_temporary_window(keep: bool) {
    let Some((ref kept, _)) = optional_pair(keep) else {
        return;
    };
    see(kept);
}

fn projected_parameter_window((ref kept, moved): (String, String)) {
    consume(moved);
    see(kept);
}

fn projected_extended_window() {
    let r = &pair().1;
    see(r);
}

struct Guard<'a>(&'a std::cell::Cell<u8>, u8);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() * 10 + self.1);
    }
}

fn shared_temporary_cleanup(flag: bool) -> u8 {
    let trace = std::cell::Cell::new(0);
    {
        let _guard = if flag {
            &(Guard(&trace, 1), 0).0
        } else {
            &(Guard(&trace, 2), 0).0
        };
    }
    trace.get()
}
