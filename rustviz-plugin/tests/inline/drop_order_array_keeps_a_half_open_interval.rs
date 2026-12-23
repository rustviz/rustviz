fn halves(packet: Box<[String; 6]>) -> (String, String) {
    let [first, .., last] = *packet;
    (first, last)
}
