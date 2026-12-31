// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
import java.util.*;
import java.util.concurrent.*;
import referencegame.server.ServerConfig.GameData;

/** Time the primary-key lookup plus price read, outside of startup and verification. */
public final class ServerBench {
    private static final int SAMPLES = 32768;

    private static long percentile(long[] sorted, int pct) {
        return sorted[(sorted.length * pct + 99) / 100 - 1];
    }

    private static void run(String format, String language, GameData root, ServerLoad.Reader reader,
                            int extra, int threads) throws Exception {
        ExecutorService pool = Executors.newFixedThreadPool(threads);
        try {
            CountDownLatch ready = new CountDownLatch(threads);
            CountDownLatch start = new CountDownLatch(1);
            List<Future<Long>> results = new ArrayList<>();
            long[] latency = new long[SAMPLES * threads];
            for (int worker = 0; worker < threads; worker++) {
                int base = worker * SAMPLES;
                results.add(pool.submit(() -> {
                    long[] ids = new long[SAMPLES];
                    long expected = 0;
                    for (int j = 0; j < SAMPLES; j++) {
                        long index = ((base + j) * 7919L) % extra;
                        ids[j] = 1000000L + index;
                        expected += index % 99 + 1;
                    }
                    ready.countDown();
                    start.await();
                    long sum = 0;
                    for (int j = 0; j < SAMPLES; j++) {
                        long t = System.nanoTime();
                        long price = reader.price(root, ids[j]);
                        latency[base + j] = System.nanoTime() - t;
                        sum += price;
                    }
                    long finish = System.nanoTime();
                    ServerLoad.check(sum == expected);
                    reader.verify(root);
                    return finish;
                }));
            }
            ServerLoad.check(ready.await(60, TimeUnit.SECONDS));
            long before = ServerLoad.gc(false);
            long begin = System.nanoTime();
            start.countDown();
            long end = begin;
            for (Future<Long> result : results) {
                end = Math.max(end, result.get(90, TimeUnit.SECONDS));
            }
            long collections = ServerLoad.gc(false) - before;
            Arrays.sort(latency);
            System.out.printf(Locale.ROOT, "%s,%s,%d,%d,%d,%d,%.2f,%d%n", format, language,
                threads, percentile(latency, 50), percentile(latency, 90), percentile(latency, 99),
                latency.length * 1000.0 / (end - begin), collections);
        } finally {
            pool.shutdownNow();
        }
    }

    public static void main(String[] args) throws Exception {
        String format = args[0];
        int extra = Integer.parseInt(args[1]);
        var kotlin = (ServerLoad.Reader)Class.forName("KotlinServer").getConstructor().newInstance();
        long begin = System.nanoTime();
        GameData root = GameData.load(ServerLoad.loader(format));
        long loadMs = (System.nanoTime() - begin) / 1000000;
        ServerLoad.check(root.getItems().size() == extra + 9);
        System.gc();
        System.out.printf("format=%s rows=%d load_ms=%d used=%d%n",
            format, root.getItems().size(), loadMs, ServerLoad.used());
        for (int i = 0; i < extra; i++) {
            long id = 1000000L + i;
            long expected = i % 99 + 1;
            ServerLoad.check(ServerLoad.JAVA.price(root, id) == expected);
            ServerLoad.check(kotlin.price(root, id) == expected);
        }
        System.out.println("format,language,threads,p50_ns,p90_ns,p99_ns,Mops_s,gc");
        for (int threads : new int[]{1, 4, 8, 16, 32}) {
            run(format, "Java", root, ServerLoad.JAVA, extra, threads);
            run(format, "Kotlin", root, kotlin, extra, threads);
        }
    }
}
