// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

import java.nio.file.Paths
import referencegame.config.ReferenceGameConfig as C

fun main(args: Array<String>) {
    val dir = Paths.get("out/client_data")
    val loaders = listOf<C.ConfigForgeRuntimeDataLoader>(
        C.ConfigForgeBinaryRuntimeDataLoaderAdapter(dir.resolve("binary")),
        C.ConfigForgeJsonRuntimeDataLoaderAdapter(dir.resolve("json")),
        C.ConfigForgeMessagePackRuntimeDataLoaderAdapter(dir.resolve("msgpack"))
    )
    for (loader in loaders) {
        val data = C.GameData.load(loader)
        val ore = checkNotNull(data.items.getById(2001L))
        check(ore.price == args.single().toLong())
        check(ore.nameText { ctx, msg -> if (ctx == "items.name" && msg == "Iron Ore") "铁矿石" else null } == "铁矿石")
        check(ore.name == "Iron Ore" && ore.rarity(data).rarityId == 2L)
        val absent: C.ItemsRow? = data.items.getById(-1L)
        check(absent == null)
        val costs = checkNotNull(data.quests.getById(5002L)).costs
        check(costs[0].lookupClassLevel(data) === checkNotNull(data.classLevels.getByClassLevel(2L, 1L)))
        val level: Long? = costs[1].requiredLevel
        check(level == null && costs[1].lookupClassLevel(data) == null)
        check(costs[1].lookupItemId(data) === data.items.getById(2002L))
        var opens = 0
        val lazy = C.GameData.loadLazy { path -> opens++; loader.open(path) }
        check(opens == 0)
        check(lazy.items.getById(2001L)?.name == "Iron Ore")
        check(lazy.items.getById(2002L)?.name == "Oak Wood" && opens == 1)
        val all = lazy.preloadAll()
        check(all.gameRules.defaultClass(all).name == "Warrior")
        println("PASS " + loader.javaClass.simpleName)
    }

    val tmp = java.nio.file.Files.createTempDirectory("configforge-kotlin")
    val file = tmp.resolve("items.bin")
    try {
        val lazy = C.GameData.loadLazy(C.ConfigForgeBinaryRuntimeDataLoaderAdapter(tmp))
        for (code in listOf("CF_RT_IO", "CF_RT_DECODE")) {
            val error = runCatching { lazy.items }.exceptionOrNull()
            check(error is configforge.runtime.binary.ConfigForgeRuntimeException && error.code() == code) {
                "Expected $code, got $error"
            }
            java.nio.file.Files.write(file, byteArrayOf(0))
        }
        java.nio.file.Files.copy(dir.resolve("binary/items.bin"), file, java.nio.file.StandardCopyOption.REPLACE_EXISTING)
        check(lazy.items.getById(2001L)?.price == args.single().toLong())
    } finally {
        java.nio.file.Files.deleteIfExists(file)
        java.nio.file.Files.deleteIfExists(tmp)
    }
}
