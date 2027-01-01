// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
package configforge.runtime.snapshots;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Base64;
import java.util.HashMap;
import java.util.Map;
import java.util.stream.Collectors;

/** A single eager load. The host supplies a trusted manifest from the publisher. */
public final class SnapshotBatch {
    private final Path directory;
    private final Map<String, String> remaining = new HashMap<>();
    private final long version;

    SnapshotBatch(Path directory, String manifest) {
        this.directory = directory;
        var lines = manifest.lines().iterator();
        if (!lines.hasNext()) throw new IllegalArgumentException("Empty manifest");
        version = Long.parseLong(lines.next());
        if (version < 0) throw new IllegalArgumentException("Negative version");
        while (lines.hasNext()) {
            String[] entry = lines.next().split("\t", -1);
            if (entry.length != 2 || !validName(entry[0]) ||
                    remaining.putIfAbsent(entry[0], entry[1]) != null) {
                throw new IllegalArgumentException("Invalid or duplicate manifest entry");
            }
        }
        if (remaining.isEmpty()) throw new IllegalArgumentException("Empty batch");
    }

    private static boolean validName(String name) {
        return !name.isEmpty() && !name.equals(".") && !name.equals("..") &&
            name.chars().noneMatch(c -> c == '/' || c == '\\' || Character.isISOControl(c));
    }

    private static String digest(byte[] bytes) {
        try {
            return Base64.getEncoder().encodeToString(MessageDigest.getInstance("SHA-256").digest(bytes));
        } catch (NoSuchAlgorithmException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    /** Run on a finished export in a dedicated directory, before distributing the files. */
    public static String manifest(long version, Path directory, String suffix) throws IOException {
        if (version < 0 || suffix.isEmpty()) throw new IllegalArgumentException("Invalid batch");
        StringBuilder result = new StringBuilder().append(version).append('\n');
        try (var files = Files.list(directory)) {
            var paths = files.filter(Files::isRegularFile)
                .filter(p -> p.getFileName().toString().endsWith(suffix))
                .sorted().collect(Collectors.toList());
            if (paths.isEmpty()) throw new IllegalArgumentException("Empty batch");
            for (Path path : paths) {
                String name = path.getFileName().toString();
                if (!validName(name)) throw new IllegalArgumentException("Invalid file name");
                result.append(name).append('\t').append(digest(Files.readAllBytes(path))).append('\n');
            }
        }
        return result.toString();
    }

    public long version() { return version; }

    /** Decode this exact array. Never reopen the path after checking its digest. */
    public byte[] read(String name) {
        String expected = remaining.get(name);
        if (expected == null) throw new IllegalArgumentException("Unexpected table: " + name);
        try {
            byte[] bytes = Files.readAllBytes(directory.resolve(name));
            if (!digest(bytes).equals(expected)) throw new IllegalArgumentException("Digest mismatch: " + name);
            remaining.remove(name);
            return bytes;
        } catch (IOException error) {
            throw new UncheckedIOException("Cannot load " + name, error);
        }
    }

    void checkComplete() {
        if (!remaining.isEmpty()) throw new IllegalArgumentException("Unused tables: " + remaining.keySet());
    }
}
