// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import java.nio.file.Paths
import referencegame.config.ReferenceGameConfig as C

fun main(args: Array<String>) {
    val loader = C.ConfigForgeFORMATRuntimeDataLoaderAdapter(Paths.get("data"))
    Measure.run(object : Measure.Client {
        override fun load(): C.GameData = C.GameData.load(loader)
        override fun firstTable(): C.ItemsTable = C.GameData.loadLazy(loader).items
        override fun query(items: C.ItemsTable, ids: LongArray): Long {
            var sum = 0L
            for (id in ids) sum += checkNotNull(items.getById(id)).price
            return sum
        }
    }, args)
}
