# SPDX-License-Identifier: Apache-2.0
extends Node
const Numbers = preload("res://integer.gd")
const A = preload("res://a.gd")
const B = preload("res://b.gd")

func _ready() -> void:
    if not FileAccess.file_exists("res://widths.bin"):
        print("CF_PROBE_MISSING")
        get_tree().quit(1)
        return
    if not verify() or not preload("check.gd").verify():
        get_tree().quit(2)
        return
    if OS.get_environment("CONFIG_FORGE_GODOT_BENCH") == "1":
        for count in [10000, 100000]:
            for binary in [false, true]:
                var loader = Loader.new("res://" + str(count), binary)
                var start := Time.get_ticks_usec()
                var loaded = TextConfig.GameData.load_all(loader)
                var elapsed := Time.get_ticks_usec() - start
                if not loaded.ok or loaded.value.widths.get_by_id(count - 1).id != count - 1:
                    get_tree().quit(3)
                    return
                print("CF_BENCH ", count, " bin=", binary, " usec=", elapsed, " bytes=", OS.get_static_memory_usage())
    print("CF_PROBE_OK")
    get_tree().quit(0)

const TextConfig = preload("wide_text.gd")
const NativeConfig = preload("wide_native.gd")
const Loader = preload("loader.gd")

func verify() -> bool:
    if not verify_vectors(): return false
    for binary in [false, true]:
        var escaped = preload("keywords.gd").GameData.load_all(Loader.new("res://", binary))
        if not escaped.ok or escaped.value.signal_.get_by_id(42).func_ != 42: return false
        var zero = escaped.value.signal_.find_by_optional(0)
        if zero.size() != 1 or zero[0].func_ != 43: return false
        var alternative = preload("alternative.gd").GameData.load_all(Loader.new("res://binary" if binary else "res://json", binary))
        if not alternative.ok: return false
        var quest = alternative.value.quests.get_by_type_order("story", 1)
        if quest.quest_id != 5001 or quest.quest_type != "story": return false
        if quest.costs[1].required_class_id != null or quest.costs[0].required_class_id != 2: return false
        if alternative.value.game_rules.spawn_position["x"] != 1.5: return false
        if alternative.value.rarity_levels.get_by_id(1).standard_color["r"] != 128.0: return false
        var updated = preload("game_config.gd").GameData.lazy(Loader.new("res://changed", binary))
        if updated.fetch("items").get_by_id(2001).price != 6: return false
        var ref = weakref(updated)
        updated = null
        if ref.get_ref() != null: return false
    for binary in [false, true]:
        var loader = Loader.new("res://", binary)
        var ok = TextConfig.GameData.load_all(loader)
        if not ok.ok: return false
        var row = ok.value.widths.get_by_id(4294967295)
        if row.large != "18446744073709551615" or row.numbers[0] != row.large: return false
        var rejected = NativeConfig.GameData.load_all(loader)
        if rejected.ok or rejected.error.path != "widths[0].large": return false
    for folder in ["revision", "short", "trailing"]:
        var bad = TextConfig.GameData.load_all(Loader.new("res://" + folder, true))
        if bad.ok or bad.error.code != ("CF_RT_SCHEMA_MISMATCH" if folder == "revision" else "CF_RT_DECODE"): return false
    var rows: Array[A.Row] = [A.Row.new()]
    var other := B.Row.new()
    var record = JSON.parse_string(FileAccess.get_file_as_string("res://widths.json")).rows[0]
    var bytes := FileAccess.get_file_as_bytes("res://widths.bin")
    if bytes.slice(0, 4).get_string_from_ascii() != "CFGB" or bytes[15] < 128:
        return false
    var native := Numbers.Policy.INT
    var text := Numbers.Policy.STRING
    rows[0].id = Numbers.parse_decimal(record.unsigned_value, true, native)
    other.id = Numbers.parse_decimal(record.wide, false, native)
    if rows[0].id != 9007199254740991 or other.id != -9223372036854775807 - 1:
        return false
    if Numbers.parse_decimal(record.large, true, text) != "18446744073709551615":
        return false
    if Numbers.parse_decimal(record.large, true, native) != null:
        return false
    if Numbers.parse_decimal("00042", true, text) != "42":
        return false
    if Numbers.parse_decimal("9223372036854775807", true, native) != 9223372036854775807:
        return false
    for bad in ["", "-1", "1a", "1.0", "18446744073709551616"]:
        if Numbers.parse_decimal(bad, true, text) != null:
            return false
    return Numbers.parse_decimal("9223372036854775808", true, native) == null

func verify_vectors() -> bool:
    var reader = Loader.new("res://vectors")
    var payload = func(name):
        return JSON.parse_string(FileAccess.get_file_as_string("res://vectors/" + name + ".json"))
    var scalar = payload.call("scalar_compat").rows[0]
    if reader.read_value(["Int"], scalar.level) != 12: return false
    if reader.read_value(["Bool"], scalar.disabled_text) != false: return false
    if reader.read_value(["Bool"], scalar.enabled_bool) != true: return false
    if reader.read_value(["Float"], scalar.ratio) != 1.5: return false
    var items = payload.call("collection_envelope").rows
    if reader.read_value(["list", ["String"]], items[0].tags) != ["weapon", "starter"]: return false
    if reader.read_value(["Int"], items[1].id) != 1002: return false
    if reader.read_value(["Int"], payload.call("object_table").default_class_id) != 10: return false
    if reader.read_value(["Int"], payload.call("nested_struct").rows[0].reward.item_id) != 3001: return false
    if reader.read_value(["Int"], payload.call("fragment").rows[0].effect.amount) != 50: return false
    if reader.read_value(["String"], payload.call("escaped_string").rows[0].text) != "line\nnext\t\"quoted\"": return false
    if reader.error != null: return false
    for test in [["Bool", scalar.invalid_bool], ["Float", scalar.non_finite_float], ["Int", scalar.overflow_int]]:
        reader.error = null
        reader.read_value([test[0]], test[1])
        if reader.error == null: return false
    return true
