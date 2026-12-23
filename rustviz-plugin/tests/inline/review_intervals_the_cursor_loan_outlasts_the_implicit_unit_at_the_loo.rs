enum Link {
    More(Box<Node>),
    End,
}

struct Node {
    tag: String,
    next: Link,
}

fn append_exclaim(head: &mut Link) {
    let mut cur = head;
    while let Link::More(node) = cur {
        node.tag.push('!');
        cur = &mut node.next;
    }
}
