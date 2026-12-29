fn check(data: &GameData) {
    let server = server::GameData::load(&FsJsonRuntimeDataLoader::new("out/server/json")).unwrap();
    for (id, client_visible, server_visible) in [
        (5001, true, true),
        (5002, true, false),
        (5003, true, true),
        (5004, false, true),
    ] {
        assert_eq!(data.quests.get_by_id(id).is_some(), client_visible);
        assert_eq!(server.quests.get_by_id(id).is_some(), server_visible);
    }
    assert_eq!(data.quests.iter_by_prerequisite(5001).len(), 2);
    assert_eq!(server.quests.iter_by_prerequisite(5001).len(), 1);
    println!("5002 client only, 5004 server only");
}
