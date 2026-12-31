// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import java.nio.file.Path;
import java.util.Arrays;
import referencegame.config.ReferenceGameConfig.*;

public final class Measure {
    public interface Client {
        GameData load();
        ItemsTable firstTable();
        long query(ItemsTable items, long[] ids);
    }

    public static void main(String[] args) {
        var loader = new ConfigForgeFORMATRuntimeDataLoaderAdapter(Path.of("data"));
        run(new Client() {
            public GameData load() { return GameData.load(loader); }
            public ItemsTable firstTable() { return GameData.loadLazy(loader).getItems(); }
            public long query(ItemsTable items, long[] ids) {
                long sum = 0;
                for (long id : ids) sum += items.getById(id).getPrice();
                return sum;
            }
        }, args);
    }

    private static long heap() {
        System.gc();
        Runtime runtime = Runtime.getRuntime();
        return runtime.totalMemory() - runtime.freeMemory();
    }

    private static String stats(long[] samples, double divisor) {
        Arrays.sort(samples);
        return String.format(java.util.Locale.ROOT, "%.2f,%.2f",
            samples[(samples.length - 1) / 2] / divisor,
            samples[(int)Math.ceil(samples.length * 0.9) - 1] / divisor);
    }

    // Keep all copies reachable. The first load establishes the post-warmup baseline.
    private static final GameData[] RETAINED = new GameData[4];

    private static long retainedBytes(Client client) {
        long[] deltas = new long[RETAINED.length - 1];
        RETAINED[0] = client.load();
        long before = heap();
        for (int i = 1; i < RETAINED.length; i++) {
            RETAINED[i] = client.load();
            long after = heap();
            deltas[i - 1] = after - before;
            before = after;
        }
        Arrays.sort(deltas);
        if (deltas[1] <= 0) throw new AssertionError("Unstable heap measurement");
        return deltas[1];
    }

    public static void run(Client client, String[] args) {
        String timings = time(client, args);
        System.out.println(timings + "," + retainedBytes(client));
    }

    private static String time(Client client, String[] args) {
        int extra = Integer.parseInt(args[0]);
        int n = Integer.parseInt(args[1]);
        long[] ids = new long[100000];
        long expected = 0;
        for (int i = 0; i < ids.length; i++) {
            int index = (i * 7919) % extra;
            ids[i] = 1000000L + index;
            expected += index % 99 + 1;
        }
        long[] eager = new long[n], first = new long[n], lookup = new long[n];
        for (int i = -3; i < n; i++) {
            long start = System.nanoTime();
            GameData data = client.load();
            long loaded = System.nanoTime();
            ItemsTable items = client.firstTable();
            long opened = System.nanoTime();
            long sum = client.query(data.getItems(), ids);
            long queried = System.nanoTime();
            if (sum != expected || client.query(items, ids) != expected ||
                data.getItems().getById(-1) != null ||
                data.getItems().getById(2001).rarity(data).getRarityId() != 2 ||
                data.getItems().getById(1000000L + extra - 1) == null) {
                throw new AssertionError("Unexpected query result");
            }
            if (i >= 0) {
                eager[i] = loaded - start;
                first[i] = opened - loaded;
                lookup[i] = queried - opened;
            }
        }
        return stats(eager, 1e6) + "," + stats(first, 1e6) + "," + stats(lookup, ids.length);
    }
}
