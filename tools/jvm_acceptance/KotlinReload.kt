// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import configforge.runtime.snapshots.SnapshotStore
import referencegame.server.ServerConfig.GameData
import java.nio.file.Path

class KotlinReload : ReloadChecks.Client {
    override fun verify(snapshot: SnapshotStore.Snapshot<GameData>) {
        val root = snapshot.root()
        val expected = if (snapshot.version() != 2L) 5L else 9L
        check(root.items.getById(2001L).price == expected)
        check(root.gameRules.starterGold == expected * 100)
        check(root.gameRules.starterItems(root).first().price == expected)
    }

    override fun publish(store: SnapshotStore<GameData>, dir: Path, manifest: String) {
        val pinned = store.current()
        val next = store.reload(dir, manifest)
        check(next === store.current() && next.root() !== pinned.root())
        verify(pinned)
        verify(next)
    }
}
