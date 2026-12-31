// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import referencegame.server.ServerConfig as C
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

fun main(args: Array<String>) {
    val delegate = ServerLoad.loader(args.single())
    val verify = KotlinServer()
    val active = AtomicReference(C.GameData.load(delegate))
    val captured = active.get()
    verify.verify(captured)
    captured.gameRules.starterItemIds[0] = -1
    captured.gameRules.starterReward.itemIds[0] = -1
    check(captured.gameRules.starterItemIds[0] == 2001L)
    check(captured.gameRules.starterReward.itemIds[0] == 2001L)
    val count = AtomicInteger()
    val flaky = C.ConfigForgeRuntimeDataLoader { path ->
        if (path == "widths" && count.incrementAndGet() <= 2) error("injected missing table")
        delegate.open(path)
    }
    val lazy = C.GameData.loadLazy(flaky)
    val partial = lazy.items
    ServerChecks.expectFailure({ active.set(lazy.preloadAll()) }, "injected missing table")
    check(active.get() === captured)
    ServerChecks.expectFailure({ lazy.widths }, "injected missing table")
    val candidate = lazy.preloadAll()
    check(candidate.items === partial && count.get() == 3)
    check(active.getAndSet(candidate) === captured)
    check(active.get().items !== captured.items)
    verify.verify(captured)
    verify.verify(active.get())
    println("PASS Kotlin server " + args.single())
}
