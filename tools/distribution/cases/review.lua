package.path = "out/client_lua/?.lua;out/client_lua/?/init.lua;" .. package.path
local game = require("reference_game_config")
local quest = game.quests().get_by_id(5001)
local id = quest.costs[1].item_id
local item = game.items().get_by_id(id)
print(quest.quest_id, id, item.name)
assert(id == 2003 and item.name == "Health Herb")
