using System;
using System.Collections.Generic;
using ConfigForge.Runtime.BinaryReader;
using ConfigForge.Runtime.JsonReader;
using ConfigForge.Runtime.MessagePackReader;
using ReferenceGame.Config;

static void Check(bool condition, string message)
{
    if (!condition)
    {
        throw new Exception(message);
    }
}

var dataDir = Environment.GetEnvironmentVariable("DATA_DIR") ?? throw new Exception("DATA_DIR missing");
var msgpackDataDir = Environment.GetEnvironmentVariable("MSGPACK_DATA_DIR") ?? throw new Exception("MSGPACK_DATA_DIR missing");
var binaryDataDir = Environment.GetEnvironmentVariable("BIN_DATA_DIR") ?? throw new Exception("BIN_DATA_DIR missing");

CheckRuntime(new JsonRuntimeDataLoader(dataDir), "json eager");
CheckLazyRuntime(new JsonRuntimeDataLoader(dataDir), "json lazy");
CheckRuntime(new MessagePackRuntimeDataLoader(msgpackDataDir), "messagepack eager");
CheckLazyRuntime(new MessagePackRuntimeDataLoader(msgpackDataDir), "messagepack lazy");
CheckRuntime(new BinaryRuntimeDataLoader(binaryDataDir), "binary eager");
CheckLazyRuntime(new BinaryRuntimeDataLoader(binaryDataDir), "binary lazy");
CheckRuntime(new ConfigForgeJsonRuntimeDataLoaderAdapter(dataDir), "json generated adapter eager");
CheckLazyRuntime(new CountingAdapter(new ConfigForgeJsonRuntimeDataLoaderAdapter(dataDir)), "json generated adapter lazy");
CheckRuntime(new ConfigForgeMessagePackRuntimeDataLoaderAdapter(msgpackDataDir), "messagepack generated adapter eager");
CheckLazyRuntime(new CountingAdapter(new ConfigForgeMessagePackRuntimeDataLoaderAdapter(msgpackDataDir)), "messagepack generated adapter lazy");
CheckRuntime(new ConfigForgeBinaryRuntimeDataLoaderAdapter(binaryDataDir), "binary generated adapter eager");
CheckLazyRuntime(new CountingAdapter(new ConfigForgeBinaryRuntimeDataLoaderAdapter(binaryDataDir)), "binary generated adapter lazy");

static void CheckRuntime(IConfigForgeRuntimeDataLoader loader, string label)
{
    var data = GameData.Load(loader);
    var costs = data.Quests.GetById(5001)!.Costs!;
    Check(costs[0].LookupClassLevel(data) == data.ClassLevels.GetByClassLevel(2, 1) && costs[1].LookupClassLevel(data) == null, label + ": composite cost lookup failed");
    var firstOrigin = costs[0].LookupOrigin(data);
    var secondOrigin = costs[1].LookupOrigin(data);
    Check(firstOrigin?.ClassLevels == data.ClassLevels.GetByClassLevel(1, 2) && firstOrigin?.LootPools == null, label + ": level origin failed");
    Check(secondOrigin?.LootPools == data.LootPools.GetByPoolEntry(100, 2) && secondOrigin?.ClassLevels == null, label + ": pool origin failed");
    var profession = costs[0].LookupScopeId(data);
    var rarity = costs[1].LookupScopeId(data);
    Check(profession?.Classes == data.Classes.GetById(2) && profession?.RarityLevels == null, label + ": profession lookup failed");
    Check(rarity?.RarityLevels == data.RarityLevels.GetById(2) && rarity?.Classes == null, label + ": rarity lookup failed");
    Check(ReferenceEquals(data.Quests.GetById(5001)?.Costs?[0].LookupItemId(data), data.Items.GetById(2001)), label + ": struct list lookup failed");
    Check(data.Items.GetById(2001)?.Name == "Iron Ore", label + ": eager item lookup failed");
    Check(data.Items.GetById(2001)?.Rarity(data).RarityId == 2, label + ": item rarity relation failed");
    Check(data.RarityLevels.GetById(5)?.RarityId == 5, label + ": rarity id index failed");
    Check(data.RarityLevels.GetById(2)?.StandardColor.R == 255.0, label + ": rarity color field load failed");
    Check(data.GameRules.DefaultClass(data).Name == "Warrior", label + ": relation lookup failed");
    Check(data.GameRules.StarterItems(data).Count == 2, label + ": list relation lookup failed");
    Check(data.GameRules.SpawnPosition.X == 1.5 && data.GameRules.SpawnPosition.Z == 3.5, label + ": vector field load failed");
    Check(data.GameRules.GridSize.X == 16 && data.GameRules.GridSize.Y == 9, label + ": int vector field load failed");
    Check(data.Items.GetById(2001)?.NameText(new TestTranslator()) == "铁矿石", label + ": text helper translation failed");
}

static void CheckLazyRuntime(ICountingRuntimeDataLoader loader, string label)
{
    var lazy = new LazyGameData(loader);
    Check(loader.OpenCount == 0, label + ": lazy loader opened data before first access");
    Check(lazy.Items.GetById(2001)?.Name == "Iron Ore", label + ": lazy item lookup failed");
    Check(loader.OpenCount == 1, label + ": lazy loader should open items once");
    Check(lazy.Items.GetById(2002)?.Name == "Oak Wood", label + ": lazy cache lookup failed");
    Check(loader.OpenCount == 1, label + ": lazy cache should avoid duplicate load");
    var eagerFromLazy = lazy.PreloadAll();
    Check(eagerFromLazy.GameRules.DefaultClass(eagerFromLazy).Name == "Warrior", label + ": preload relation failed");
    Check(eagerFromLazy.RarityLevels.GetById(2)?.StandardColor.B == 255.0, label + ": preload rarity color field failed");
    Check(eagerFromLazy.GameRules.SpawnPosition.Y == 2.5, label + ": preload vector field failed");
}

sealed class TestTranslator : ITextTranslator
{
    public string? Translate(string context, string text)
    {
        return context == "items.name" && text == "Iron Ore" ? "铁矿石" : null;
    }
}

interface ICountingRuntimeDataLoader : IConfigForgeRuntimeDataLoader
{
    int OpenCount { get; }
}

sealed class CountingAdapter : ICountingRuntimeDataLoader
{
    private readonly IConfigForgeRuntimeDataLoader _loader;

    public CountingAdapter(IConfigForgeRuntimeDataLoader loader)
    {
        _loader = loader;
    }

    public int OpenCount { get; private set; }

    public IConfigForgeRuntimeDataReader Open(string path)
    {
        OpenCount++;
        return _loader.Open(path);
    }
}

sealed class JsonRuntimeDataLoader : ICountingRuntimeDataLoader
{
    private readonly JsonRuntimeDataFileLoader _loader;
    public int OpenCount => _loader.OpenCount;

    public JsonRuntimeDataLoader(string root)
    {
        _loader = new JsonRuntimeDataFileLoader(root);
    }

    public IConfigForgeRuntimeDataReader Open(string path)
    {
        return new JsonRuntimeDataReaderAdapter(_loader.OpenReader(path));
    }
}

sealed class MessagePackRuntimeDataLoader : ICountingRuntimeDataLoader
{
    private readonly MessagePackRuntimeDataFileLoader _loader;
    public int OpenCount => _loader.OpenCount;

    public MessagePackRuntimeDataLoader(string root)
    {
        _loader = new MessagePackRuntimeDataFileLoader(root);
    }

    public IConfigForgeRuntimeDataReader Open(string path)
    {
        return new MessagePackRuntimeDataReaderAdapter(_loader.OpenReader(path));
    }
}

sealed class BinaryRuntimeDataLoader : ICountingRuntimeDataLoader
{
    private readonly BinaryRuntimeDataFileLoader _loader;
    public int OpenCount => _loader.OpenCount;

    public BinaryRuntimeDataLoader(string root)
    {
        _loader = new BinaryRuntimeDataFileLoader(root);
    }

    public IConfigForgeRuntimeDataReader Open(string path)
    {
        return new BinaryRuntimeDataReaderAdapter(_loader.OpenReader(path));
    }
}

sealed class JsonRuntimeDataReaderAdapter : IConfigForgeRuntimeDataReader
{
    private readonly JsonRuntimeDataReader _reader;

    public JsonRuntimeDataReaderAdapter(JsonRuntimeDataReader reader)
    {
        _reader = reader;
    }

    public void EnterRequiredField(string name) => _reader.EnterRequiredField(name);
    public bool EnterOptionalField(string name) => _reader.EnterOptionalField(name);
    public void ExitField() => _reader.ExitField();
    public ulong? SchemaRevision() => _reader.SchemaRevision();
    public int ReadRowCount() => _reader.ReadRowCount();
    public void EnterRow(int index) => _reader.EnterRow(index);
    public void ExitRow() => _reader.ExitRow();
    public int ReadListLength() => _reader.ReadListLength();
    public void EnterListElement(int index) => _reader.EnterListElement(index);
    public void ExitListElement() => _reader.ExitListElement();
    public void BeginRecord(int optionalSlotCount) => _reader.BeginRecord(optionalSlotCount);
    public void EndRecord() => _reader.EndRecord();
    public int ReadEnumIndex(IReadOnlyList<string> variants) => _reader.ReadEnumIndex(variants);
    public void EnsureExhausted() => _reader.EnsureExhausted();
    public long ReadInt() => _reader.ReadInt();
    public double ReadFloat() => _reader.ReadFloat();
    public bool ReadBool() => _reader.ReadBool();
    public string ReadString() => _reader.ReadString();
}

sealed class MessagePackRuntimeDataReaderAdapter : IConfigForgeRuntimeDataReader
{
    private readonly MessagePackRuntimeDataReader _reader;

    public MessagePackRuntimeDataReaderAdapter(MessagePackRuntimeDataReader reader)
    {
        _reader = reader;
    }

    public void EnterRequiredField(string name) => _reader.EnterRequiredField(name);
    public bool EnterOptionalField(string name) => _reader.EnterOptionalField(name);
    public void ExitField() => _reader.ExitField();
    public ulong? SchemaRevision() => _reader.SchemaRevision();
    public int ReadRowCount() => _reader.ReadRowCount();
    public void EnterRow(int index) => _reader.EnterRow(index);
    public void ExitRow() => _reader.ExitRow();
    public int ReadListLength() => _reader.ReadListLength();
    public void EnterListElement(int index) => _reader.EnterListElement(index);
    public void ExitListElement() => _reader.ExitListElement();
    public void BeginRecord(int optionalSlotCount) => _reader.BeginRecord(optionalSlotCount);
    public void EndRecord() => _reader.EndRecord();
    public int ReadEnumIndex(IReadOnlyList<string> variants) => _reader.ReadEnumIndex(variants);
    public void EnsureExhausted() => _reader.EnsureExhausted();
    public long ReadInt() => _reader.ReadInt();
    public double ReadFloat() => _reader.ReadFloat();
    public bool ReadBool() => _reader.ReadBool();
    public string ReadString() => _reader.ReadString();
}

sealed class BinaryRuntimeDataReaderAdapter : IConfigForgeRuntimeDataReader
{
    private readonly BinaryRuntimeDataReader _reader;

    public BinaryRuntimeDataReaderAdapter(BinaryRuntimeDataReader reader)
    {
        _reader = reader;
    }

    public void EnterRequiredField(string name) => _reader.EnterRequiredField(name);
    public bool EnterOptionalField(string name) => _reader.EnterOptionalField(name);
    public void ExitField() => _reader.ExitField();
    public ulong? SchemaRevision() => _reader.SchemaRevision();
    public int ReadRowCount() => _reader.ReadRowCount();
    public void EnterRow(int index) => _reader.EnterRow(index);
    public void ExitRow() => _reader.ExitRow();
    public int ReadListLength() => _reader.ReadListLength();
    public void EnterListElement(int index) => _reader.EnterListElement(index);
    public void ExitListElement() => _reader.ExitListElement();
    public void BeginRecord(int optionalSlotCount) => _reader.BeginRecord(optionalSlotCount);
    public void EndRecord() => _reader.EndRecord();
    public int ReadEnumIndex(IReadOnlyList<string> variants) => _reader.ReadEnumIndex(variants);
    public void EnsureExhausted() => _reader.EnsureExhausted();
    public long ReadInt() => _reader.ReadInt();
    public double ReadFloat() => _reader.ReadFloat();
    public bool ReadBool() => _reader.ReadBool();
    public string ReadString() => _reader.ReadString();
}
