-- Run from the examples root with Lua 5.3+.
package.path = "sword/out/?.lua;sword/out/?/init.lua;" .. package.path
local sword = require("game").items().get_by_id(1001)
assert(sword, "Missing item 1001")
print(sword.name, sword.attack)
assert(sword.attack == tonumber(arg[1]), "Expected attack=" .. tostring(arg[1]))
