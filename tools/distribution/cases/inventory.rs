fn add(data: &GameData, bag: &mut Vec<(i64, i64)>, id: i64, mut count: i64) -> bool {
    let Some(item) = data.items.get_by_id(id) else {
        return false;
    };
    if count <= 0 {
        return false;
    }
    let cap = item.stack.as_ref().map_or(1, |stack| stack.max_stack);
    let mut next = bag.clone();
    for (key, size) in &mut next {
        if *key == id {
            let n = count.min(cap - *size);
            *size += n;
            count -= n;
        }
    }
    while count > 0 {
        if next.len() >= 3 {
            return false;
        }
        let n = count.min(cap);
        next.push((id, n));
        count -= n;
    }
    *bag = next;
    true
}

fn check(data: &GameData) {
    let mut bag = vec![(2001, 998)];
    assert!(add(data, &mut bag, 2001, 3));
    assert_eq!(bag, [(2001, 999), (2001, 2)]);
    assert!(!add(data, &mut bag, 3001, 2));
    assert_eq!(bag.len(), 2);
    assert!(add(data, &mut bag, 3001, 1));
    assert!(!add(data, &mut bag, 404, 1));
    println!("bag = {bag:?}");
}
