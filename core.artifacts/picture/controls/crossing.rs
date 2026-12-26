// Each alternative can continue into more than one path.
enum Part { Left(String), Right(String), Empty }

fn select(items: Vec<Part>, stop: bool) {
    for item in items {
        let keep = match item {
            Part::Left(s) | Part::Right(s) if stop && s.is_empty() => {
                continue;
            }
            Part::Left(s) | Part::Right(s) => s,
            Part::Empty => continue,
        };
        drop(keep);
    }
}
