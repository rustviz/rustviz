// Each caller provides its own live alias, optional payload, and branch.
// Runtime assertions check values and drop counts independently.
struct Item<'a>(&'a std::cell::Cell<usize>);
impl Drop for Item<'_> {
    fn drop(&mut self) { self.0.set(self.0.get() + 1); }
}
fn receive(value: String) -> usize { value.len() }

use std::sync::atomic::{AtomicUsize, Ordering};
static TOTAL: AtomicUsize = AtomicUsize::new(0);
struct Part;
impl Drop for Part {
    fn drop(&mut self) { TOTAL.fetch_add(1, Ordering::Relaxed); }
}

fn flags(flag: bool) -> usize {
    let ticket = Part;
    let parts = (Part, Part);
    if flag {
        drop(ticket);
        drop(parts.0);
    }
    TOTAL.load(Ordering::Relaxed)
}

fn array(flag: bool) {
    let mut values = [String::from("a"), String::from("b"), String::from("c")];
    if flag {
        let [first, .., last] = values;
        drop(first);
        drop(last);
        values = [String::from("x"), String::from("y"), String::from("z")];
    }
    assert_eq!(values[1], if flag { "y" } else { "b" });
}

fn size_of_label(label: &String) -> usize {
    let length = label.len();
    let duplicate = label.clone();
    assert_eq!(duplicate, *label);
    length
}

fn pack(input: String) -> (String, u8) {
    let result = (input, 6);
    result
}

fn replace(flag: bool, source: String) -> String {
    let mut saved = String::from("previous");
    if flag {
        saved = source;
    }
    saved
}

static UNION_DROPS: AtomicUsize = AtomicUsize::new(0);
union Choice {
    count: u32,
    text: std::mem::ManuallyDrop<String>,
}
impl Drop for Choice {
    fn drop(&mut self) { UNION_DROPS.fetch_add(1, Ordering::Relaxed); }
}
fn fields(flag: bool) {
    let choices = (flag.then(|| String::from("first")), Some(String::from("second")));
    if let (Some(ref selected), _) | (_, Some(ref selected)) = choices {
        assert_eq!(selected.as_str(), if flag { "first" } else { "second" });
    }
    assert!(choices.1.is_some());
    let digits = vec![3, 1, 4];
    assert_eq!(digits, [3, 1, 4]);
    let repeat = vec![7; 3];
    assert_eq!(repeat, [7, 7, 7]);
    let mut north = String::from("N");
    let mut east = String::from("E");
    let mut south = String::from("S");
    (north, east, south) = (south, north, east);
    assert_eq!(north, "S");
    assert_eq!(east, "N");
    assert_eq!(south, "E");
    let before = UNION_DROPS.load(Ordering::Relaxed);
    let tag = Choice { count: 2 };
    let pair = (String::from("first"), String::from("second"));
    let r = &pair.1;
    assert_eq!(r.len(), 6);
    let mut final_text = String::from("old");
    if flag {
        final_text = pair.0;
    } else {
        assert_eq!(pair.1, "second");
    }
    assert_eq!(final_text, if flag { "first" } else { "old" });
    drop(tag);
    assert_eq!(UNION_DROPS.load(Ordering::Relaxed), before + 1);
}

fn choose<'a>(a: &'a mut Option<String>, b: &'a mut Option<String>) -> &'a mut Option<String> {
    if a.is_some() { a } else { b }
}

fn alternate(flag: bool) {
    let mut a = if flag { Some(String::from("a")) } else { None };
    let mut b = Some(String::from("b"));
    let sample = choose(&mut a, &mut b).take();
    if let Some(inner) = &sample && inner.len() > 1 {
        unreachable!();
    }
    assert_eq!(sample.unwrap(), if flag { "a" } else { "b" });
    assert!(a.is_none());
    assert_eq!(b.is_some(), flag);
}

fn exercise(flag: bool, owner: &mut Vec<u32>, mut maybe: Option<String>) {
    alternate(flag);
    let (fresh, code) = pack(String::from("new"));
    assert_eq!(code, 6);
    let buffer = replace(flag, fresh);
    assert_eq!(size_of_label(&buffer), if flag { 3 } else { 8 });
    let start = TOTAL.load(Ordering::Relaxed);
    assert_eq!(flags(flag), start + if flag { 2 } else { 0 });
    assert_eq!(TOTAL.load(Ordering::Relaxed), start + 3);
    array(flag);
    fields(flag);
    let bundle = (String::from("inner"), 23);
    std::hint::black_box(&bundle);
    drop(bundle);
    let count = std::cell::Cell::new(0);
    {
        let pair = (Item(&count), Item(&count));
        if flag {
            drop(pair.0);
        }
        assert_eq!(count.get(), usize::from(flag));
    }
    assert_eq!(count.get(), 2);

    let packet = if flag { Some(String::from("payload")) } else { None };
    if let Some(body) = packet {
        assert_eq!(body, "payload");
    }
    let answer = Some(41);
    if let Some(bit) = answer {
        assert_eq!(bit + 1, 42);
    }
    assert_eq!(answer, Some(41));

    let countable = Some(22);
    while let Some(copied) = countable {
        assert_eq!(copied, 22);
        break;
    }
    let owned = Some(String::from("kept"));
    while let Some(taken) = owned {
        assert_eq!(taken, "kept");
        break;
    }
    let other = String::from("alternative");
    let carried = if flag {
        (Some(&buffer), 1)
    } else {
        (Some(&other), 2)
    };
    assert_eq!(carried.0.unwrap().len(), if flag { 3 } else { 11 });

    let old = maybe.take();
    let view = &maybe;
    assert!(view.is_none());
    drop(old);

    let staged = if flag {
        String::from("first")
    } else {
        String::from("second")
    };
    let data = (String::from("left"), 23);
    let (text, number) = data;
    assert_eq!(text, "left");
    assert_eq!(number, 23);
    let size = receive(staged);
    assert_eq!(size, if flag { 5 } else { 6 });

    let alpha = String::from("first");
    let beta = String::from("second");
    let (left, right) = (beta, alpha);
    assert_eq!(left, "second");
    assert_eq!(right, "first");
    let tag = String::from("tag");
    if flag {
        assert_eq!(tag.len(), 3);
    } else {
        assert_eq!(tag.as_bytes()[0], b't');
    }
    drop(tag);

    owner.push(5);
    let words = vec![String::from("first"), String::from("second")];
    let mut total = 0;
    for word in &words {
        total += word.len();
    }
    assert_eq!(total, 11);
    let token = Some(&words);
    if let Some(found) = token {
        let r = found;
        assert!(std::ptr::eq(r, &words));
    }
}
