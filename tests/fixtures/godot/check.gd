# SPDX-License-Identifier: Apache-2.0
extends RefCounted
const Config = preload("game_config.gd")
const Loader = preload("loader.gd")

static func verify() -> bool:
    for binary in [false, true]:
        var loader = Loader.new("res://binary" if binary else "res://json", binary)
        var result = Config.GameData.load_all(loader)
        if not result.ok:
            print(result.error)
            return false
        var data = result.value
        var item = data.items.get_by_id(2001)
        if item.price != 5 or item.stack.max_stack != 999: return false
        if data.class_levels.get_by_class_level(1,2).min_exp != 100: return false
        if data.game_rules_starter_items(data.game_rules)[1].id != 2002: return false
        if data.items.find_by_rarity(2).is_empty(): return false
        if data.game_rules.grid_size != Vector2i(16,9): return false
        var lazy = Config.GameData.lazy(loader)
        loader.root = "res://missing"
        if lazy.fetch("items") != null or lazy.error.code != "CF_RT_IO": return false
        loader.root = "res://binary" if binary else "res://json"
        var table = lazy.fetch("items")
        if table == null or lazy.fetch("items") != table or not lazy.preload_all(): return false
    return true
