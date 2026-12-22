// T::Item is only known through the function's own bounds.
enum Step<T: Iterator> { One(T::Item), Done }

fn advance<T: Iterator>(mut source: T) -> Option<T::Item> {
    let step = match source.next() {
        Some(item) => Step::<T>::One(item),
        None => Step::Done,
    };
    match step {
        Step::One(item) => Some(item),
        Step::Done => None,
    }
}
