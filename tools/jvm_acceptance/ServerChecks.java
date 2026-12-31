// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import referencegame.server.ServerConfig.*;

/** Functional checks run outside benchmark and soak intervals. */
public final class ServerChecks {
    private static void require(boolean condition, String description) {
        if (!condition) throw new AssertionError(description);
    }

    private static void rejectGetter(Class<?> type, String method) {
        try {
            type.getMethod(method);
            throw new AssertionError("Client field exposed: " + method);
        } catch (NoSuchMethodException expected) {
            // The server must omit this field entirely, even if it is empty.
        }
    }

    private static void mutateCopies(GameData root) {
        root.getGameRules().getStarterItemIds()[0] = -1;
        root.getGameRules().getStarterReward().getItemIds()[0] = -1;
        root.getQuests().getById(5001).getCosts()[0] = null;
        root.getWidths().getById(4294967295L).getNumbers()[0] = null;
        require(root.getGameRules().getStarterItemIds()[0] == 2001, "row array");
        require(root.getGameRules().getStarterReward().getItemIds()[0] == 2001, "struct array");
        require(root.getQuests().getById(5001).getCosts()[0] != null, "struct list");
        require(root.getWidths().getById(4294967295L).getNumbers()[0] != null, "uint64 list");
        var items = root.getItems().findByRarity(2);
        require(!items.isEmpty(), "rarity index");
        try {
            items.clear();
            throw new AssertionError("mutable index result");
        } catch (UnsupportedOperationException expected) {
            require(root.getItems().findByRarity(2).size() == items.size(), "index changed");
        }
    }

    private static void concurrentFirstRead(String format) throws Exception {
        ConfigForgeRuntimeDataLoader delegate = ServerLoad.loader(format);
        var opens = new ConcurrentHashMap<String, AtomicInteger>();
        var lazy = GameData.loadLazy(path -> {
            opens.computeIfAbsent(path, k -> new AtomicInteger()).incrementAndGet();
            return delegate.open(path);
        });
        require(opens.isEmpty(), "lazy opened before access");
        var workers = Executors.newFixedThreadPool(32);
        var gate = new CyclicBarrier(32);
        try {
            var reads = new ArrayList<Future<ItemsTable>>();
            for (int i = 0; i < 32; i++) {
                reads.add(workers.submit(() -> {
                    gate.await(30, TimeUnit.SECONDS);
                    var rules = lazy.getGameRules();
                    var linked = rules.starterItems(lazy);
                    var table = lazy.getItems();
                    require(linked.get(0) == table.getById(2001) &&
                            linked.get(1) == table.getById(2002), "partial list");
                    var ore = table.getById(2001);
                    require(ore.rarity(lazy) == lazy.getRarityLevels().getById(2), "wrong link");
                    return table;
                }));
            }
            for (var read : reads) {
                require(read.get(90, TimeUnit.SECONDS) == lazy.getItems(), "duplicate instance");
            }
            require(opens.size() == 3, "unexpected lazy loads");
            var root = lazy.preloadAll();
            require(root.getItems() == lazy.getItems(), "preload replaced table");
            require(opens.values().stream().allMatch(n -> n.get() == 1), "duplicate open");
            mutateCopies(root);
            ServerLoad.JAVA.verify(root);
        } finally {
            workers.shutdownNow();
        }
    }

    static void expectFailure(Runnable action, String expected) {
        try {
            action.run();
        } catch (RuntimeException error) {
            for (Throwable t = error; t != null; t = t.getCause()) {
                if (t.toString().contains(expected)) return;
            }
            throw new AssertionError("Expected " + expected, error);
        }
        throw new AssertionError("Accepted " + expected);
    }

    private static void retry(String format) throws Exception {
        boolean binary = format.equals("binary");
        Path src = Path.of(format, binary ? "widths.bin" : "widths.msgpack");
        Path tmp = Files.createTempDirectory(Path.of("."), "fault");
        Path file = tmp.resolve(src.getFileName());
        ConfigForgeRuntimeDataLoader broken = binary
            ? new ConfigForgeBinaryRuntimeDataLoaderAdapter(tmp)
            : new ConfigForgeMessagePackRuntimeDataLoaderAdapter(tmp);
        var lazy = GameData.loadLazy(broken);
        expectFailure(lazy::getWidths, "failed to read runtime data");
        byte[] original = Files.readAllBytes(src);
        Files.write(file, new byte[]{(byte)0xc1});
        expectFailure(lazy::getWidths, binary ? "truncated" : "unsupported MessagePack marker");
        if (binary) {
            byte[] invalid = original.clone();
            invalid[4] ^= 1;
            Files.write(file, invalid);
            expectFailure(lazy::getWidths, "unsupported binary runtime data version");
            invalid = original.clone();
            invalid[8] ^= 1;
            Files.write(file, invalid);
            expectFailure(lazy::getWidths, "Schema revision mismatch");
        } else {
            // No revision in this format. Supply a table missing the required fields.
            Files.copy(Path.of(format, "rarity_levels.msgpack"), file, StandardCopyOption.REPLACE_EXISTING);
            expectFailure(lazy::getWidths, "missing required field");
        }
        Files.write(file, original);
        require(lazy.getWidths().getById(4294967295L).getWide() == Long.MIN_VALUE, "retry");
    }

    public static void main(String[] args) throws Exception {
        rejectGetter(ItemsRow.class, "getName");
        rejectGetter(QuestsRow.class, "getTitle");
        rejectGetter(RarityLevelsRow.class, "getBackgroundIcon");
        concurrentFirstRead(args[0]);
        retry(args[0]);
        System.out.println("PASS Java server " + args[0]);
    }
}
