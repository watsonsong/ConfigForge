# SPDX-License-Identifier: Apache-2.0
extends RefCounted

# The generator chooses the policy once per module. null indicates invalid input.
enum Policy { STRING, INT }

static func parse_decimal(raw: String, unsigned: bool, policy: Policy) -> Variant:
    if policy != Policy.STRING and policy != Policy.INT:
        return null
    var negative := raw.begins_with("-")
    if unsigned and negative:
        return null
    var digits := raw.substr(1) if negative else raw
    if digits.is_empty():
        return null
    var first := 0
    for i in digits.length():
        var c := digits.unicode_at(i)
        if c < 48 or c > 57:
            return null
        if c == 48 and first == i and i < digits.length() - 1:
            first += 1
    digits = digits.substr(first)
    var limit := "9223372036854775808" if negative else "9223372036854775807"
    if unsigned and policy == Policy.STRING:
        limit = "18446744073709551615"
    if digits.length() > limit.length() or (digits.length() == limit.length() and digits > limit):
        return null
    if unsigned and policy == Policy.STRING:
        return digits
    if negative and digits == "9223372036854775808":
        return -9223372036854775807 - 1
    return -digits.to_int() if negative else digits.to_int()
