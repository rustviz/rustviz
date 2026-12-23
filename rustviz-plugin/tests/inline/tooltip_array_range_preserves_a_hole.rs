fn hole(a: [String; 16]) {
    let [front, _, rest @ ..] = a;
    drop(front);
    drop(rest);
}
