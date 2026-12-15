use std::cell::RefCell;

struct Packet {
    text: String,
    count: u32,
}

fn example(mut count: u32, data: String) {
    let source = String::from("note");
    let number = count;
    let mut packet = Packet {
        text: String::new(),
        count,
    };
    let view = &source;
    println!("{view} {number} {data}");
    if count == 0 {
        count += 1;
    } else {
        count += 2;
    }
    assert!(count > number);
    assert_eq!(packet.count, number);
    assert!(packet.text.is_empty());
    assert_eq!(source.len(), 4);
    let values = vec![count, count];
    let repeated = vec![count; 2];
    let cell = RefCell::new(count);
    assert_eq!(values, repeated);
    assert_eq!(*cell.borrow(), values[0]);
    inspect(&count);
    adjust(&mut count);
    assert_eq!(count, values[0] + 1);
    println!("{}", packet.text);
    let focus = &packet.text;
    let duplicate = focus;
    let choice = if count > 3 { 1 } else { 0 };
    let result = choice;
    let size = duplicate.len();
    assert_eq!(size, 0);
    let writer = &mut packet.text;
    writer.push('p');
    assert_eq!(packet.text, "p");
    let part = packet.count;
    let separate = Packet {
        text: String::new(),
        count,
    };
    let extracted = separate.text;
    assert_eq!(part, number);
    assert!(extracted.is_empty());
    assert_eq!(result, u32::from(count > 3));
}

fn inspect(p: &u32) {
    assert!(*p > 0);
}
fn adjust(p: &mut u32) {
    *p += 1;
}

fn main() {
    let mut n = 5;
    update(&mut n);
    assert_eq!(n, 10);
    example(0, String::from("first"));
    example(2, String::from("second"));
}

fn update(word: &mut u32) {
    let old = *word;
    let doubled = old + old;
    *word = doubled;
}
