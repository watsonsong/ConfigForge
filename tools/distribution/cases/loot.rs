fn draw(data: &GameData, pool: i64, level: i64, tickets: &[i64]) -> Vec<i64> {
    let drops = &data.loot_pools;
    let mut groups = Vec::new();
    let mut items = Vec::new();
    for &ticket in tickets {
        let hit = drops.choose_filtered_by_pool(
            pool,
            |r| {
                (r.min_player_level..=r.max_player_level).contains(&level)
                    && !groups.contains(&r.reward_group)
            },
            |total| {
                assert!((0..total).contains(&ticket));
                ticket
            },
        );
        let Some(row) = hit else { break };
        groups.push(row.reward_group);
        items.push(row.item_id);
    }
    items
}

fn check(data: &GameData) {
    assert_eq!(draw(data, 100, 20, &[0, 0, 0]), [2001, 2003]);
    assert_eq!(draw(data, 100, 20, &[50, 0]), [2002, 2003]);
    assert!(draw(data, 100, 23, &[0]).is_empty());
    assert_eq!(data.loot_pools.iter_active_by_eligible(200, 23).count(), 2);
    println!("level 20: ore + herbs; level 23: no drops in pool 100");
}
