import java.nio.file.Path;
import java.nio.file.Paths;
import configforge.runtime.binary.ConfigForgeBinaryRuntimeDataLoader;
import configforge.runtime.binary.ConfigForgeBinaryRuntimeDataReader;
import configforge.runtime.json.ConfigForgeJsonRuntimeDataLoader;
import configforge.runtime.json.ConfigForgeJsonRuntimeDataReader;
import configforge.runtime.messagepack.ConfigForgeMessagePackRuntimeDataLoader;
import configforge.runtime.messagepack.ConfigForgeMessagePackRuntimeDataReader;
import referencegame.config.ReferenceGameConfig;

public final class RuntimeCheck {
    public static void main(String[] args) throws Exception {
        Path dataDir = Paths.get(System.getenv("DATA_DIR"));
        Path msgpackDataDir = Paths.get(System.getenv("MSGPACK_DATA_DIR"));
        Path binaryDataDir = Paths.get(System.getenv("BIN_DATA_DIR"));
        checkRuntime(new JsonRuntimeDataLoader(dataDir), "json eager");
        checkLazyRuntime(new JsonRuntimeDataLoader(dataDir), "json lazy");
        checkRuntime(new MessagePackRuntimeDataLoader(msgpackDataDir), "messagepack eager");
        checkLazyRuntime(new MessagePackRuntimeDataLoader(msgpackDataDir), "messagepack lazy");
        checkRuntime(new BinaryRuntimeDataLoader(binaryDataDir), "binary eager");
        checkLazyRuntime(new BinaryRuntimeDataLoader(binaryDataDir), "binary lazy");
        checkRuntime(new ReferenceGameConfig.ConfigForgeJsonRuntimeDataLoaderAdapter(dataDir), "json generated adapter eager");
        checkLazyRuntime(new CountingAdapter(new ReferenceGameConfig.ConfigForgeJsonRuntimeDataLoaderAdapter(dataDir)), "json generated adapter lazy");
        checkRuntime(new ReferenceGameConfig.ConfigForgeMessagePackRuntimeDataLoaderAdapter(msgpackDataDir), "messagepack generated adapter eager");
        checkLazyRuntime(new CountingAdapter(new ReferenceGameConfig.ConfigForgeMessagePackRuntimeDataLoaderAdapter(msgpackDataDir)), "messagepack generated adapter lazy");
        checkRuntime(new ReferenceGameConfig.ConfigForgeBinaryRuntimeDataLoaderAdapter(binaryDataDir), "binary generated adapter eager");
        checkLazyRuntime(new CountingAdapter(new ReferenceGameConfig.ConfigForgeBinaryRuntimeDataLoaderAdapter(binaryDataDir)), "binary generated adapter lazy");
    }

    static void checkRuntime(ReferenceGameConfig.ConfigForgeRuntimeDataLoader loader, String label) {
        ReferenceGameConfig.GameData data = ReferenceGameConfig.GameData.load(loader);
        var costs = data.getQuests().getById(5002).getCosts();
        check(costs[0].lookupClassLevel(data) == data.getClassLevels().getByClassLevel(2, 1) && costs[1].lookupClassLevel(data) == null, label + ": composite cost lookup failed");
        var firstOrigin = costs[0].lookupOrigin(data);
        var secondOrigin = costs[1].lookupOrigin(data);
        check(firstOrigin.getClassLevels() == data.getClassLevels().getByClassLevel(1, 2) && firstOrigin.getLootPools() == null, label + ": level origin failed");
        check(secondOrigin.getLootPools() == data.getLootPools().getByPoolEntry(100, 2) && secondOrigin.getClassLevels() == null, label + ": pool origin failed");
        var profession = costs[0].lookupScopeId(data);
        var rarity = costs[1].lookupScopeId(data);
        check(profession.getClasses() == data.getClasses().getById(2) && profession.getRarityLevels() == null, label + ": profession lookup failed");
        check(rarity.getRarityLevels() == data.getRarityLevels().getById(2) && rarity.getClasses() == null, label + ": rarity lookup failed");
        check(data.getQuests().getById(5002).getCosts()[1].lookupItemId(data) == data.getItems().getById(2002), label + ": struct list lookup failed");
        check(data.getItems().getById(2001).getName().equals("Iron Ore"), label + ": eager item lookup failed");
        check(data.getItems().getById(2001).rarity(data).getRarityId() == 2, label + ": item rarity relation failed");
        check(data.getRarityLevels().getById(5).getRarityId() == 5, label + ": rarity id index failed");
        check(data.getRarityLevels().getById(2).getStandardColor().r() == 255.0, label + ": rarity color field load failed");
        check(data.getGameRules().defaultClass(data).getName().equals("Warrior"), label + ": relation lookup failed");
        check(data.getGameRules().starterItems(data).size() == 2, label + ": list relation lookup failed");
        check(data.getGameRules().getSpawnPosition().x() == 1.5 && data.getGameRules().getSpawnPosition().z() == 3.5, label + ": vector field load failed");
        check(data.getGameRules().getGridSize().x() == 16 && data.getGameRules().getGridSize().y() == 9, label + ": int vector field load failed");
        check(data.getItems().getById(2001).nameText(new TestTranslator()).equals("铁矿石"), label + ": text helper translation failed");
    }

    static void checkLazyRuntime(CountingRuntimeDataLoader lazyLoader, String label) {
        ReferenceGameConfig.LazyGameData lazy = new ReferenceGameConfig.LazyGameData(lazyLoader);
        check(lazyLoader.openCount() == 0, label + ": lazy loader opened data before first access");
        check(lazy.getItems().getById(2001).getName().equals("Iron Ore"), label + ": lazy item lookup failed");
        check(lazyLoader.openCount() == 1, label + ": lazy loader should open items once");
        check(lazy.getItems().getById(2002).getName().equals("Oak Wood"), label + ": lazy cache lookup failed");
        check(lazyLoader.openCount() == 1, label + ": lazy cache should avoid duplicate load");
        ReferenceGameConfig.GameData eagerFromLazy = lazy.preloadAll();
        check(eagerFromLazy.getGameRules().defaultClass(eagerFromLazy).getName().equals("Warrior"), label + ": preload relation failed");
        check(eagerFromLazy.getRarityLevels().getById(2).getStandardColor().b() == 255.0, label + ": preload rarity color field failed");
        check(eagerFromLazy.getGameRules().getSpawnPosition().y() == 2.5, label + ": preload vector field failed");
    }

    static void check(boolean condition, String message) {
        if (!condition) {
            throw new RuntimeException(message);
        }
    }

    static final class TestTranslator implements ReferenceGameConfig.TextTranslator {
        public String translate(String context, String text) {
            return context.equals("items.name") && text.equals("Iron Ore") ? "铁矿石" : null;
        }
    }

    interface CountingRuntimeDataLoader extends ReferenceGameConfig.ConfigForgeRuntimeDataLoader {
        int openCount();
    }

    static final class CountingAdapter implements CountingRuntimeDataLoader {
        private final ReferenceGameConfig.ConfigForgeRuntimeDataLoader loader;
        int openCount;

        CountingAdapter(ReferenceGameConfig.ConfigForgeRuntimeDataLoader loader) {
            this.loader = loader;
        }

        public int openCount() {
            return openCount;
        }

        public ReferenceGameConfig.ConfigForgeRuntimeDataReader open(String path) {
            openCount++;
            return loader.open(path);
        }
    }

    static final class JsonRuntimeDataLoader implements CountingRuntimeDataLoader {
        private final ConfigForgeJsonRuntimeDataLoader loader;
        int openCount;

        JsonRuntimeDataLoader(Path root) {
            this.loader = new ConfigForgeJsonRuntimeDataLoader(root);
        }

        public int openCount() {
            return openCount;
        }

        public ReferenceGameConfig.ConfigForgeRuntimeDataReader open(String path) {
            openCount++;
            return new JsonRuntimeDataReaderAdapter(loader.openReader(path));
        }
    }

    static final class MessagePackRuntimeDataLoader implements CountingRuntimeDataLoader {
        private final ConfigForgeMessagePackRuntimeDataLoader loader;
        int openCount;

        MessagePackRuntimeDataLoader(Path root) {
            this.loader = new ConfigForgeMessagePackRuntimeDataLoader(root);
        }

        public int openCount() {
            return openCount;
        }

        public ReferenceGameConfig.ConfigForgeRuntimeDataReader open(String path) {
            openCount++;
            return new MessagePackRuntimeDataReaderAdapter(loader.openReader(path));
        }
    }

    static final class BinaryRuntimeDataLoader implements CountingRuntimeDataLoader {
        private final ConfigForgeBinaryRuntimeDataLoader loader;
        int openCount;

        BinaryRuntimeDataLoader(Path root) {
            this.loader = new ConfigForgeBinaryRuntimeDataLoader(root);
        }

        public int openCount() {
            return openCount;
        }

        public ReferenceGameConfig.ConfigForgeRuntimeDataReader open(String path) {
            openCount++;
            return new BinaryRuntimeDataReaderAdapter(loader.openReader(path));
        }
    }

    static final class JsonRuntimeDataReaderAdapter implements ReferenceGameConfig.ConfigForgeRuntimeDataReader {
        private final ConfigForgeJsonRuntimeDataReader reader;

        JsonRuntimeDataReaderAdapter(ConfigForgeJsonRuntimeDataReader reader) {
            this.reader = reader;
        }

        public void enterRequiredField(String name) { reader.enterRequiredField(name); }
        public boolean enterOptionalField(String name) { return reader.enterOptionalField(name); }
        public void exitField() { reader.exitField(); }
        public Long schemaRevision() { return reader.schemaRevision(); }
        public int readRowCount() { return reader.readRowCount(); }
        public void enterRow(int index) { reader.enterRow(index); }
        public void exitRow() { reader.exitRow(); }
        public int readListLength() { return reader.readListLength(); }
        public void enterListElement(int index) { reader.enterListElement(index); }
        public void exitListElement() { reader.exitListElement(); }
        public void beginRecord(int optionalSlotCount) { reader.beginRecord(optionalSlotCount); }
        public void endRecord() { reader.endRecord(); }
        public int readEnumIndex(String[] variants) { return reader.readEnumIndex(variants); }
        public void ensureExhausted() { reader.ensureExhausted(); }
        public long readInt() { return reader.readInt(); }
        public double readFloat() { return reader.readFloat(); }
        public boolean readBool() { return reader.readBool(); }
        public String readString() { return reader.readString(); }
    }

    static final class MessagePackRuntimeDataReaderAdapter implements ReferenceGameConfig.ConfigForgeRuntimeDataReader {
        private final ConfigForgeMessagePackRuntimeDataReader reader;

        MessagePackRuntimeDataReaderAdapter(ConfigForgeMessagePackRuntimeDataReader reader) {
            this.reader = reader;
        }

        public void enterRequiredField(String name) { reader.enterRequiredField(name); }
        public boolean enterOptionalField(String name) { return reader.enterOptionalField(name); }
        public void exitField() { reader.exitField(); }
        public Long schemaRevision() { return reader.schemaRevision(); }
        public int readRowCount() { return reader.readRowCount(); }
        public void enterRow(int index) { reader.enterRow(index); }
        public void exitRow() { reader.exitRow(); }
        public int readListLength() { return reader.readListLength(); }
        public void enterListElement(int index) { reader.enterListElement(index); }
        public void exitListElement() { reader.exitListElement(); }
        public void beginRecord(int optionalSlotCount) { reader.beginRecord(optionalSlotCount); }
        public void endRecord() { reader.endRecord(); }
        public int readEnumIndex(String[] variants) { return reader.readEnumIndex(variants); }
        public void ensureExhausted() { reader.ensureExhausted(); }
        public long readInt() { return reader.readInt(); }
        public double readFloat() { return reader.readFloat(); }
        public boolean readBool() { return reader.readBool(); }
        public String readString() { return reader.readString(); }
    }

    static final class BinaryRuntimeDataReaderAdapter implements ReferenceGameConfig.ConfigForgeRuntimeDataReader {
        private final ConfigForgeBinaryRuntimeDataReader reader;

        BinaryRuntimeDataReaderAdapter(ConfigForgeBinaryRuntimeDataReader reader) {
            this.reader = reader;
        }

        public void enterRequiredField(String name) { reader.enterRequiredField(name); }
        public boolean enterOptionalField(String name) { return reader.enterOptionalField(name); }
        public void exitField() { reader.exitField(); }
        public Long schemaRevision() { return reader.schemaRevision(); }
        public int readRowCount() { return reader.readRowCount(); }
        public void enterRow(int index) { reader.enterRow(index); }
        public void exitRow() { reader.exitRow(); }
        public int readListLength() { return reader.readListLength(); }
        public void enterListElement(int index) { reader.enterListElement(index); }
        public void exitListElement() { reader.exitListElement(); }
        public void beginRecord(int optionalSlotCount) { reader.beginRecord(optionalSlotCount); }
        public void endRecord() { reader.endRecord(); }
        public int readEnumIndex(String[] variants) { return reader.readEnumIndex(variants); }
        public void ensureExhausted() { reader.ensureExhausted(); }
        public long readInt() { return reader.readInt(); }
        public double readFloat() { return reader.readFloat(); }
        public boolean readBool() { return reader.readBool(); }
        public String readString() { return reader.readString(); }
    }
}
