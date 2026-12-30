# SPDX-License-Identifier: Apache-2.0
extends RefCounted
const Numbers = preload("integer.gd")
const CONTRACT = "1.0"
const MAX_BYTES = 268435456
const MAX_COUNT = 1000000
var root: String
var binary: bool
var bytes: PackedByteArray
var pos := 0
var error = null
var location: String
var variants: Dictionary
var native: bool

func _init(directory: String, use_binary := false):
    root = directory
    binary = use_binary

func fail(code := "CF_RT_DECODE"):
    if error == null:
        error = {"code": code, "path": location, "offset": pos, "message": code + " at " + location}
    return null

func open(table: String, spec: Array, enums: Dictionary, as_int: bool) -> Dictionary:
    error = null
    location = table
    pos = 0
    variants = enums
    native = as_int
    var value = read_table(table, spec)
    bytes.clear()
    return {"error": error, "value": value if error == null else null}

func read_table(table: String, spec: Array):
    if not table.is_valid_identifier():
        return fail("CF_RT_INVALID_PATH")
    var file := FileAccess.open(root.path_join(table + (".bin" if binary else ".json")), FileAccess.READ)
    if file == null: return fail("CF_RT_IO")
    var size := file.get_length()
    if size > MAX_BYTES: return fail()
    bytes = file.get_buffer(size)
    file.close()
    if bytes.size() != size: return fail("CF_RT_IO")
    var doc
    if binary:
        if size < 16 or bytes.slice(0,8) != PackedByteArray([67,70,71,66,1,0,16,0]) or bytes.slice(8,16) != PackedByteArray(spec[2]):
            return fail("CF_RT_SCHEMA_MISMATCH")
        pos = 16
    else:
        var parser := JSON.new()
        if parser.parse(utf8(bytes)) != OK or not parser.data is Dictionary: return fail()
        doc = parser.data
    var result
    if spec[1] == null:
        result = record(spec[0], doc)
    else:
        if not binary:
            if not doc.get("rows") is Array or not doc.get("meta") is Dictionary or doc.meta.get("name") != table:
                return fail()
        var count = varuint() if binary else doc.rows.size()
        if count > MAX_COUNT: return fail()
        result = spec[1].new()
        for idx in spec[3]: result.indexes[idx[0]] = {}
        for i in count:
            location = table + "[" + str(i) + "]"
            var row = record(spec[0], null if binary else doc.rows[i])
            if error != null: return null
            result.rows.append(row)
            for idx in spec[3]:
                if idx.size() > 3 and not row.present.has_all(idx[3]): continue
                var key = []
                for field in idx[2]: key.append(row.get(field))
                var index = result.indexes[idx[0]]
                if idx[1]:
                    if index.has(key): return fail()
                    index[key] = row
                else:
                    if not index.has(key): index[key] = []
                    index[key].append(row)
    if binary and pos != size: return fail()
    return result

func take(n: int) -> PackedByteArray:
    if n < 0 or n > bytes.size() - pos:
        fail()
        return PackedByteArray()
    pos += n
    return bytes.slice(pos - n, pos)

func varuint() -> int:
    var value := 0
    for shift in range(0, 56, 7):
        if pos >= bytes.size(): break
        var byte := bytes[pos]
        pos += 1
        value |= (byte & 127) << shift
        if byte < 128: return value
    fail()
    return 0

func utf8(data: PackedByteArray) -> String:
    var text := data.get_string_from_utf8()
    if text.to_utf8_buffer() != data: fail()
    return text

func number(raw):
    if binary:
        var data := take(8)
        if error != null: return 0.0
        raw = data.decode_double(0)
    if (raw is float or raw is int or (raw is String and raw.is_valid_float())) and is_finite(float(raw)):
        return float(raw)
    fail()
    return 0.0

func record(kind, raw):
    if not binary and not raw is Dictionary: return fail()
    var obj = kind.new()
    var fields = kind.layout()
    var bits := PackedByteArray()
    if binary:
        var slots := 0
        for f in fields:
            if not f[1]: slots += 1
        bits = take((slots + 7) >> 3)
        if error != null: return null
    var slot := 0
    var parent := location
    for f in fields:
        var key = f[0]
        location = parent + "." + key
        if binary and not f[1]:
            slot += 1
            if not (bits[(slot - 1) >> 3] & (1 << ((slot - 1) & 7))): continue
        if not binary and raw.get(key) == null:
            if f[1]: return fail("CF_RT_NOT_FOUND")
            continue
        var value = read_value(f[2], null if binary else raw[key])
        if error != null: return null
        var prop = f[3] if f.size() > 3 else key
        if value is Array and obj.get(prop) is Array: obj.get(prop).assign(value)
        else: obj.set(prop, value)
        obj.present[key] = true
    location = parent
    return obj

func read_value(desc, raw):
    var kind = desc[0]
    match kind:
        "record": return record(desc[1], raw)
        "list":
            if not binary and not raw is Array: return fail()
            var count = varuint() if binary else raw.size()
            if count > MAX_COUNT: return fail()
            var items = []
            var parent := location
            for i in count:
                location = parent + "[" + str(i) + "]"
                items.append(read_value(desc[1], null if binary else raw[i]))
                if error != null: return null
            location = parent
            return items
        "enum", "enum_name":
            var names = variants[desc[1]]
            var index = varuint() if binary else names.find(raw)
            if index < 0 or index >= names.size(): return fail()
            return names[index] if kind == "enum_name" else index
        "Float": return number(raw)
        "Bool":
            if binary:
                var b := take(1)
                if b.is_empty(): return fail()
                raw = b[0]
            match raw:
                true, "true", "1", 1: return true
                false, "false", "0", 0: return false
            return fail()
        "Int", "Int32", "UInt32", "UInt", "Int64", "UInt64":
            if binary:
                if kind in ["Int", "Int32", "UInt32"]:
                    var n := varuint()
                    if n > 18014398509481982: return fail()
                    raw = str((n >> 1) ^ -(n & 1))
                else: raw = utf8(take(varuint()))
            if raw is float and abs(raw) <= 9007199254740991 and floor(raw) == raw: raw = str(int(raw))
            if not raw is String: return fail()
            var policy := Numbers.Policy.INT if native or kind == "UInt32" else Numbers.Policy.STRING
            var val = Numbers.parse_decimal(raw, kind.begins_with("U"), policy)
            if val == null: return fail()
            if kind == "UInt32" and val > 4294967295: return fail()
            if kind == "Int32" and (val < -2147483648 or val > 2147483647): return fail()
            return val
        "String", "Text", "Asset":
            if binary: return utf8(take(varuint()))
            if raw is String: return raw
            return fail()
    if not binary and not raw is Dictionary: return fail()
    if kind == "components":
        var components := {}
        for component in desc[1]:
            components[component] = number(null if binary else raw.get(component))
        return components
    var keys = ["r","g","b","a"] if kind == "Color" else desc[1]
    var values = []
    for key in keys:
        var x = number(null if binary else raw.get(key))
        if kind.ends_with("i") and (floor(x) != x or x < -2147483648 or x > 2147483647): return fail()
        values.append(x)
    match kind:
        "Color": return Color(values[0],values[1],values[2],values[3]) / float(desc[1])
        "Vector2": return Vector2(values[0],values[1])
        "Vector2i": return Vector2i(values[0],values[1])
        "Vector3": return Vector3(values[0],values[1],values[2])
        "Vector3i": return Vector3i(values[0],values[1],values[2])
        "Vector4": return Vector4(values[0],values[1],values[2],values[3])
        "Vector4i": return Vector4i(values[0],values[1],values[2],values[3])
    return fail("CF_RT_UNSUPPORTED")
