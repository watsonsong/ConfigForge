// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import configforge.runtime.binary.ConfigForgeBinaryRuntimeDataReader;
import configforge.runtime.messagepack.ConfigForgeMessagePackParser;
import configforge.runtime.messagepack.ConfigForgeMessagePackRuntimeDataReader;
import configforge.runtime.snapshots.SnapshotBatch;
import configforge.runtime.snapshots.SnapshotStore;
import configforge.runtime.snapshots.SnapshotStore.Snapshot;
import java.nio.file.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import referencegame.server.ServerConfig.*;
import static java.util.concurrent.TimeUnit.SECONDS;

public final class ReloadChecks {
    public interface Client {
        void verify(Snapshot<GameData> snapshot);
        void publish(SnapshotStore<GameData> store, Path dir, String manifest);
    }

    static GameData load(SnapshotBatch batch, boolean binary) {
        return GameData.load(name -> binary
            ? new ConfigForgeBinaryRuntimeDataReaderAdapter(
                new ConfigForgeBinaryRuntimeDataReader(batch.read(name + ".bin")))
            : new ConfigForgeMessagePackRuntimeDataReaderAdapter(
                new ConfigForgeMessagePackRuntimeDataReader(
                    ConfigForgeMessagePackParser.parse(batch.read(name + ".msgpack")))));
    }

    static void verify(Snapshot<GameData> snapshot) {
        GameData root = snapshot.root();
        long price = snapshot.version() != 2 ? 5 : 9;
        ServerLoad.check(root.getItems().getById(2001).getPrice() == price);
        ServerLoad.check(root.getGameRules().getStarterGold() == price * 100);
        ServerLoad.check(root.getGameRules().starterItems(root).get(0).getPrice() == price);
    }

    static void await(CountDownLatch gate) {
        try {
            ServerLoad.check(gate.await(90, SECONDS));
        } catch (InterruptedException e) {
            throw new AssertionError(e);
        }
    }

    public static void main(String[] args) throws Exception {
        Client kotlin = (Client)Class.forName("KotlinReload").getConstructor().newInstance();
        boolean binary = args[0].equals("binary");
        String suffix = binary ? ".bin" : ".msgpack";
        Path old = Path.of(args[0]), next = Path.of("next", args[0]);
        String v1 = SnapshotBatch.manifest(1, old, suffix);
        String v2 = SnapshotBatch.manifest(2, next, suffix);
        var reject = new AtomicBoolean();
        var pause = new AtomicBoolean();
        var validating = new CountDownLatch(1);
        var release = new CountDownLatch(1);
        var store = new SnapshotStore<GameData>(old, v1, batch -> load(batch, binary), root -> {
            if (reject.get()) throw new IllegalArgumentException("business rules");
            if (pause.get()) {
                validating.countDown();
                await(release);
            }
        });
        var pinned = store.current();
        verify(pinned);
        kotlin.verify(pinned);
        ServerChecks.expectFailure(() -> store.reload(old, v1), "Stale version");
        Path rules = next.resolve("game_rules" + suffix);
        byte[] original = Files.readAllBytes(rules);
        try {
            Files.write(rules, Files.readAllBytes(old.resolve(rules.getFileName())));
            ServerChecks.expectFailure(() -> store.reload(next, v2), "Digest mismatch: game_rules");
        } finally {
            Files.write(rules, original);
        }
        ServerChecks.expectFailure(() -> store.reload(next, v2 + "extra\tunused\n"), "Unused tables");
        ServerChecks.expectFailure(() -> store.reload(next, v2 + "items" + suffix + "\tx\n"), "duplicate");
        ServerChecks.expectFailure(() -> store.reload(next.resolve("missing"), v2), "Cannot load");
        reject.set(true);
        ServerChecks.expectFailure(() -> store.reload(next, v2), "business rules");
        ServerLoad.check(store.current() == pinned);
        reject.set(false);
        pause.set(true);
        System.gc();
        long baseline = ServerLoad.used();
        var peak = new AtomicLong(baseline);
        var monitor = Executors.newSingleThreadScheduledExecutor();
        var pool = Executors.newFixedThreadPool(10);
        var ready = new CountDownLatch(8);
        try {
            monitor.scheduleAtFixedRate(() -> peak.accumulateAndGet(ServerLoad.used(), Math::max),
                0, 5, TimeUnit.MILLISECONDS);
            long start = System.nanoTime();
            var writer = pool.submit(() -> kotlin.publish(store, next, v2));
            await(validating);
            var duplicate = pool.submit(() ->
                ServerChecks.expectFailure(() -> store.reload(next, v2), "Stale version"));
            var readers = new Future<?>[8];
            for (int i = 0; i < readers.length; i++) {
                boolean useKotlin = i % 2 == 0;
                readers[i] = pool.submit(() -> {
                    var held = store.current();
                    ServerLoad.check(held == pinned);
                    ready.countDown();
                    long deadline = System.nanoTime() + SECONDS.toNanos(90);
                    while (true) {
                        var current = store.current();
                        if (useKotlin) kotlin.verify(current); else verify(current);
                        if (current.version() == 2) break;
                        ServerLoad.check(System.nanoTime() < deadline);
                    }
                    if (useKotlin) kotlin.verify(held); else verify(held);
                });
            }
            await(ready);
            release.countDown();
            writer.get(90, SECONDS);
            duplicate.get(90, SECONDS);
            for (var reader : readers) reader.get(90, SECONDS);
            long millis = (System.nanoTime() - start) / 1000000;
            ServerChecks.expectFailure(() -> store.reload(old, v1), "Stale version");
            ServerLoad.check(store.current().version() == 2);
            System.gc();
            long both = ServerLoad.used();
            verify(pinned);
            kotlin.verify(store.current());
            System.out.printf("PASS reload %s elapsed_ms=%d before=%d sampled_max=%d both=%d%n",
                args[0], millis, baseline, peak.get(), both);
        } finally {
            release.countDown();
            pool.shutdownNow();
            monitor.shutdownNow();
        }
        var previous = store.current();
        var restored = store.reload(old, SnapshotBatch.manifest(3, old, suffix));
        ServerLoad.check(restored == store.current() && restored.version() == 3);
        verify(restored);
        kotlin.verify(restored);
        kotlin.verify(previous);
        System.out.println("PASS rollback " + args[0]);
    }
}
