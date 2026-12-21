struct Packet {
    text: String,
    meta: (u32, Option<String>),
}

fn build(n: u32) -> Packet {
    Packet {
        text: String::new(),
        meta: (n, None),
    }
}

fn example(count: u32, data: String) {
    let mut slot = count;
    let owned = String::from("x");
    let other;
    if count == 1 {
        other = data;
        slot += other.len() as u32;
    } else {
        slot += 2;
    }
    assert_eq!(slot, if count == 1 { 4 } else { count + 2 });
    assert_eq!(owned.len(), 1);
    assert!(slot > count);
    println!("{slot} {owned}");
    let mut packet = build(slot);
    let empty = Vec::<u8>::new();
    assert_eq!(packet.meta.0, slot);
    assert_eq!(packet.meta.1, None);
    assert_eq!(packet.text.len(), empty.len());
    let split = build(count);
    let original = String::new();
    let moved = original;
    assert!(moved.is_empty());
    let extracted = split.text;
    let part = split.meta.0;
    let snapshot = part;
    assert_eq!(snapshot, count);
    assert!(extracted.is_empty());
    assert_eq!(split.meta.0, count);
    let values = vec![slot, slot];
    let repeated = vec![slot; 2];
    let cell = std::cell::RefCell::new(slot);
    assert_eq!(values, repeated);
    assert_eq!(*cell.borrow(), values[0]);
    inspect(&slot);
    adjust(&mut slot);
    assert_eq!(slot, values[0] + 1);
    println!("{}", packet.text);
    let focus = &packet.text;
    let duplicate = focus;
    let choice = if slot > 3 { 1 } else { 0 };
    let result = choice;
    let size = duplicate.len();
    assert_eq!(size, 0);
    let writer = &mut packet.text;
    writer.push('p');
    assert_eq!(packet.text, "p");
    assert_eq!(result, u32::from(slot > 3));
}

fn inspect(p: &u32) {
    assert!(*p > 0);
}
fn adjust(p: &mut u32) {
    *p += 1;
}

fn references<'a>(incoming: &u32, mut changed: &'a u32, exclusive: &mut u32, backup: &'a u32) {
    let mut word = String::from("x");
    let initial = word.len();
    assert_eq!(initial, 1);
    let view = &word;
    let size = view.len();
    let editor = &mut word;
    let length = editor.len();
    assert_eq!(length, 1);
    editor.push('y');
    assert_eq!(editor.len(), 2);
    word.clear();
    assert_eq!(size, 1);
    let stale = view_marker();
    if *incoming > 0 {
        changed = backup;
    }
    *exclusive += *incoming;
    assert_eq!(*changed, 42);
    assert_eq!(stale, 2);
}

fn view_marker() -> usize {
    2
}

fn main() {
    let mut output = 0;
    references(&3, &7, &mut output, &42);
    assert_eq!(output, 3);
    example(1, String::from("abc"));
    example(2, String::from("abc"));
}
