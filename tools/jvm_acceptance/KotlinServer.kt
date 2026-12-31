// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import referencegame.server.ServerConfig.GameData

class KotlinServer : ServerLoad.Reader {
    override fun price(data: GameData, id: Long): Long = checkNotNull(data.items.getById(id)).price
    override fun verify(data: GameData) {
        check(data.quests.getById(5002L) == null)
        val costs = checkNotNull(data.quests.getById(5001L)).costs
        check(costs[0].lookupClassLevel(data) === checkNotNull(data.classLevels.getByClassLevel(2L, 1L)))
        check(costs[1].lookupClassLevel(data) == null)
        check(costs[1].lookupItemId(data).id == 2002L)
        check(data.gameRules.starterItems(data)[1].id == 2002L)
        check(data.items.getById(2001L).rarity(data).rarityId == 2L)
        check(data.items.getById(-1L) == null)
        val widths = checkNotNull(data.widths.getById(4294967295L))
        check(widths.wide == Long.MIN_VALUE && widths.small == Int.MIN_VALUE)
        check(widths.numbers.single().toString() == "18446744073709551615")
    }
}
