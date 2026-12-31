// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import java.lang.management.ManagementFactory;
import java.nio.file.Path;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicReference;
import referencegame.server.ServerConfig.*;

public final class ServerLoad {
    public interface Reader {
        long price(GameData data, long id);
        void verify(GameData data);
    }

    static final Reader JAVA = new Reader() {
        public long price(GameData data, long id) {
            return data.getItems().getById(id).getPrice();
        }
        public void verify(GameData data) {
            check(data.getQuests().getById(5002) == null);
            var costs = data.getQuests().getById(5001).getCosts();
            check(costs[0].lookupClassLevel(data) == data.getClassLevels().getByClassLevel(2, 1));
            check(costs[1].lookupItemId(data).getId() == 2002);
            check(data.getGameRules().starterItems(data).get(0).getId() == 2001);
            check(data.getItems().getById(2001).rarity(data).getRarityId() == 2);
            check(data.getItems().getById(-1) == null);
            var widths = data.getWidths().getById(4294967295L);
            check(widths.getWide() == Long.MIN_VALUE && widths.getSmall() == Integer.MIN_VALUE);
            check(widths.getLarge().toString().equals("18446744073709551615"));
        }
    };

    static void check(boolean ok) {
        if (!ok) throw new AssertionError("Unexpected server result");
    }

    static ConfigForgeRuntimeDataLoader loader(String format) {
        if (format.equals("binary")) return new ConfigForgeBinaryRuntimeDataLoaderAdapter(Path.of(format));
        if (format.equals("messagepack")) return new ConfigForgeMessagePackRuntimeDataLoaderAdapter(Path.of(format));
        throw new IllegalArgumentException(format);
    }

    static long used() {
        Runtime r = Runtime.getRuntime();
        return r.totalMemory() - r.freeMemory();
    }

    static long gc(boolean time) {
        long count = 0;
        for (var bean : ManagementFactory.getGarbageCollectorMXBeans()) {
            count += time ? bean.getCollectionTime() : bean.getCollectionCount();
        }
        return count;
    }

    static void soak(String format, GameData root, Reader kotlin, int extra, int seconds) throws Exception {
        var active = new AtomicReference<>(root);
        var pool = Executors.newFixedThreadPool(16);
        var results = new ArrayList<Future<Long>>();
        long start = System.nanoTime();
        long duration = TimeUnit.SECONDS.toNanos(seconds);
        try {
            for (int i = 0; i < 16; i++) {
                int worker = i;
                Reader reader = i % 2 == 0 ? JAVA : kotlin;
                results.add(pool.submit(() -> {
                    long batch = 0;
                    while (System.nanoTime() - start < duration) {
                        GameData snapshot = active.get();
                        reader.verify(snapshot);
                        for (int j = 0; j < 1024; j++) {
                            int idx = (int)(((batch * 1024 + j) * 7919 + worker) % extra);
                            check(reader.price(snapshot, 1000000L + idx) == idx % 99 + 1);
                        }
                        batch++;
                        Thread.sleep(20);
                    }
                    return batch;
                }));
            }
            while (System.nanoTime() - start < duration) {
                for (var result : results) if (result.isDone()) result.get();
                TimeUnit.NANOSECONDS.sleep(Math.min(TimeUnit.SECONDS.toNanos(10),
                    duration - (System.nanoTime() - start)));
                System.out.printf("format=%s elapsed_s=%d used=%d gc=%d gc_ms=%d%n", format,
                    (System.nanoTime() - start) / 1000000000, used(), gc(false), gc(true));
            }
            long[] batches = new long[2];
            for (int i = 0; i < results.size(); i++) {
                long count = results.get(i).get(30, TimeUnit.SECONDS);
                check(count > 0);
                batches[i % 2] += count;
            }
            System.gc();
            System.out.printf("PASS %s java=%d kotlin=%d heap_after_gc=%d%n", format,
                batches[0] * 1024, batches[1] * 1024, used());
            check(active.get() == root);
        } finally {
            pool.shutdownNow();
        }
    }

    public static void main(String[] args) throws Exception {
        Reader kotlin = (Reader)Class.forName("KotlinServer").getConstructor().newInstance();
        long start = System.nanoTime();
        var data = GameData.load(loader(args[0]));
        int extra = Integer.parseInt(args[1]);
        System.out.printf("format=%s rows=%d load_ms=%d%n", args[0], data.getItems().size(),
            (System.nanoTime() - start) / 1000000);
        JAVA.verify(data);
        kotlin.verify(data);
        check(data.getItems().getById(1000000L + extra - 1) != null);
        System.gc();
        System.out.printf("format=%s heap_start=%d gc=%d gc_ms=%d%n", args[0], used(), gc(false), gc(true));
        soak(args[0], data, kotlin, extra, Integer.parseInt(args[2]));
    }
}
