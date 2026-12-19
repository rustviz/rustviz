struct Token;
impl Drop for Token {
    fn drop(&mut self) {}
}

struct Pair { first: Token, second: Token }
struct Mixed(Token, u8);

fn split(take: bool) {
    let pair = Box::new(Pair { first: Token, second: Token });
    if take {
        drop(pair.first);
        drop(pair.second);
    }
}

fn partial(take: bool) {
    let pair = Box::new(Pair { first: Token, second: Token });
    if take {
        drop(pair.first);
    } else {
        drop(pair.first);
    }
    drop(pair.second);
}

fn nonzero(take: bool) {
    let item = Box::new(Mixed(Token, 0));
    if take {
        let _m = *item;
    }
}

fn generic<T>(item: Box<T>, take: bool) {
    if take {
        drop(*item);
    }
}

fn array0(array: Box<[String; 0]>, take: bool) {
    if take {
        let _a = *array;
    }
}

fn mixed() {
    let b = Box::new(Token);
    let t = *b;
    let b = Box::new(String::new());
    let s = *b;
    drop(t);
    drop(s);
}

fn consume_generic<T>(b: Box<T>) {
    let v = *b;
    drop(v);
}

fn consume_zst() {
    let b = Box::new(Token);
    let v = *b;
    drop(v);
}

enum Only<T> { Item(T) }

fn by_variant<T>(b: Box<Only<T>>) {
    match *b {
        Only::Item(item) => drop(item),
    }
}

fn by_variant_zero(b: Box<Only<Token>>) {
    match *b {
        Only::Item(item) => drop(item),
    }
}

fn by_variant_nonzero(b: Box<Only<String>>) {
    match *b {
        Only::Item(item) => drop(item),
    }
}
