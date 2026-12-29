fn check(data: &GameData) {
    let levels = &data.class_levels;
    assert_eq!(levels.floor_by_class_exp(1, 350).unwrap().level, 3);
    assert_eq!(levels.floor_by_class_exp(2, 350).unwrap().level, 2);
    let next = levels.next_by_class_exp(2, 350).unwrap();
    assert_eq!(next.min_exp - 350, 50);
    assert_eq!(levels.floor_by_class_exp(2, 400).unwrap().level, 3);
    assert!(levels.next_by_class_exp(2, 400).is_none());
    assert!(levels.floor_by_class_exp(99, 350).is_none());
    println!("350 XP: class 1 level 3, class 2 level 2 (+50 XP to level 3)");
}
