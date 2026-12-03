const LIMIT: u32 = 9;
struct Pair { left: i32, right: i32 }
struct Owned { text: String, count: i32 }

fn fields(p: &Pair) -> (i32, i32) {
    (p.left, p.right)
}

fn returned(text: String, count: i32) -> Owned {
    Owned { text, count }
}

fn payload(r: Result<i32, ()>) -> Result<i32, ()> {
    let n = r?;
    Ok(n)
}

fn shadowed() -> u32 {
    let value = 1;
    let value = value + 1;
    value
}

fn main() {
    let limit = LIMIT;
    let values = vec![10, 20, 30];
    let first = values[0];
    let tuple = (first, limit);
    let (item, bound) = tuple;
    let option = Some(item);
    if let Some(picked) = option {
        println!("{picked}");
    }
    let pair = Pair { left: first, right: item };
    println!("{:?}", fields(&pair));
    let owned = returned(String::from("hello"), first);
    println!("{} {} {:?} {} {}", owned.text, owned.count, payload(Ok(bound as i32)), limit, shadowed());
}

fn widen(n: u8) -> u64 {
    n as u64
}

const SIZE: usize = 2;
fn named_size() -> usize {
    let n = SIZE;
    n
}
