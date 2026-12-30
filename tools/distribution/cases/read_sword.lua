-- Run from the examples root with Lua 5.3+.
package.path = "sword/out/?.lua;sword/out/?/init.lua;" .. package.path
local sword = require("game").items().get_by_id(1001)
assert(sword, "Missing item 1001")
print(sword.name, sword.attack)
assert(sword.attack == tonumber(arg[1]), "Expected attack=" .. tostring(arg[1]))
if arg[2] then
    local expected = assert(tonumber(arg[2]), "Expected a numeric price")
    assert(sword.price == expected, "Expected price=" .. arg[2] .. ", found " .. tostring(sword.price))
    print("price=" .. tostring(sword.price))
end
