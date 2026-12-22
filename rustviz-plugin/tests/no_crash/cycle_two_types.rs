// A list whose nodes alternate between two types, walked by value (#2018).
struct Red { next: Option<Box<Black>> }
struct Black { next: Option<Box<Red>> }

fn main() {
    let mut cur = Some(Box::new(Red { next: Some(Box::new(Black { next: None })) }));
    while let Some(red) = cur {
        cur = match red.next {
            Some(black) => black.next,
            None => None,
        };
    }
}
