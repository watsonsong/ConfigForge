fn unlock(data: &GameData, done: &[i64], open: &mut Vec<i64>, level: i64, class: i64) {
    for row in data.quests.iter_by_prerequisite(5001) {
        if row
            .prerequisite_quest_ids
            .iter()
            .all(|id| done.contains(id))
            && (row.min_player_level..=row.max_player_level).contains(&level)
            && row.required_class_id.is_none_or(|id| id == class)
            && !done.contains(&row.quest_id)
            && !open.contains(&row.quest_id)
        {
            open.push(row.quest_id);
        }
    }
}

fn check(data: &GameData) {
    let mut open = Vec::new();
    unlock(data, &[], &mut open, 2, 2);
    unlock(data, &[5001], &mut open, 2, 1);
    assert!(open.is_empty());
    unlock(data, &[5001], &mut open, 2, 2);
    assert_eq!(open, [5002]);
    unlock(data, &[5001], &mut open, 3, 2);
    unlock(data, &[5001], &mut open, 3, 2);
    assert_eq!(open, [5002]);
    open.clear();
    unlock(data, &[5001], &mut open, 2, 3);
    assert!(open.is_empty());
    unlock(data, &[5001], &mut open, 3, 3);
    assert_eq!(open, [5003]);
    open.clear();
    unlock(data, &[5001, 5003], &mut open, 3, 3);
    assert!(open.is_empty());
    println!("after 5001: class 2 level 2 -> 5002, class 3 level 3 -> 5003");
}
