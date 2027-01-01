// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0
package configforge.runtime.snapshots;

import java.nio.file.Path;
import java.util.Objects;
import java.util.function.Consumer;
import java.util.function.Function;

/** One volatile publication per complete version. Capture current() once per request. */
public final class SnapshotStore<T> {
    public static final class Snapshot<T> {
        private final long version;
        private final T root;

        private Snapshot(long version, T root) {
            this.version = version;
            this.root = Objects.requireNonNull(root);
        }

        public long version() { return version; }
        public T root() { return root; }
    }

    private final Function<SnapshotBatch, T> load;
    private final Consumer<T> validate;
    private volatile Snapshot<T> active;
    private boolean loading;

    public SnapshotStore(Path directory, String manifest, Function<SnapshotBatch, T> load,
                         Consumer<T> validate) {
        this.load = Objects.requireNonNull(load);
        this.validate = Objects.requireNonNull(validate);
        reload(directory, manifest);
    }

    public Snapshot<T> current() { return active; }

    /** Writers serialize to bound concurrent builds. Any exception leaves active unchanged. */
    public synchronized Snapshot<T> reload(Path directory, String manifest) {
        if (loading) throw new IllegalStateException("Recursive reload");
        var batch = new SnapshotBatch(Objects.requireNonNull(directory), manifest);
        if (active != null && batch.version() <= active.version()) {
            throw new IllegalArgumentException("Stale version: " + batch.version());
        }
        loading = true;
        try {
            var next = new Snapshot<>(batch.version(), load.apply(batch));
            batch.checkComplete();
            validate.accept(next.root());
            active = next;
            return next;
        } finally {
            loading = false;
        }
    }
}
