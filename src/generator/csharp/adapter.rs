// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::generator::CodeWriterLike;

pub(super) fn render_standard_runtime_adapters(content: &mut impl CodeWriterLike) {
    render_csharp_standard_runtime_adapter(
        content,
        "Json",
        "ConfigForge.Runtime.SystemTextJsonReader.SystemTextJsonRuntimeDataFileLoader",
        "ConfigForge.Runtime.SystemTextJsonReader.SystemTextJsonRuntimeDataReader",
        "System.Text.Json",
        "stable",
    );
    render_csharp_standard_runtime_adapter(
        content,
        "MessagePack",
        "ConfigForge.Runtime.MessagePackReader.MessagePackRuntimeDataFileLoader",
        "ConfigForge.Runtime.MessagePackReader.MessagePackRuntimeDataReader",
        "configforge-dependency-free-messagepack-subset",
        "legacy-bootstrap",
    );
    render_csharp_standard_runtime_adapter(
        content,
        "Binary",
        "ConfigForge.Runtime.BinaryReader.BinaryRuntimeDataFileLoader",
        "ConfigForge.Runtime.BinaryReader.BinaryRuntimeDataReader",
        "configforge-binary",
        "stable",
    );
}

fn render_csharp_standard_runtime_adapter(
    content: &mut impl CodeWriterLike,
    format_name: &str,
    loader_type: &str,
    reader_type: &str,
    parser_backend: &str,
    support_level: &str,
) {
    content.raw_fmt(format_args!(
        "    // {format_name} runtime adapter backend: {parser_backend}; support level: {support_level}.\n"
    ));
    content.raw_fmt(format_args!(
        "    public sealed class ConfigForge{format_name}RuntimeDataLoaderAdapter : IConfigForgeRuntimeDataLoader\n    {{\n"
    ));
    content.raw_fmt(format_args!(
        "        private readonly {loader_type} _loader;\n\n"
    ));
    content.raw_fmt(format_args!(
        "        public ConfigForge{format_name}RuntimeDataLoaderAdapter(string root)\n            : this(new {loader_type}(root))\n        {{\n        }}\n\n"
    ));
    content.raw_fmt(format_args!(
        "        public ConfigForge{format_name}RuntimeDataLoaderAdapter({loader_type} loader)\n        {{\n            _loader = loader ?? throw new ArgumentNullException(nameof(loader));\n        }}\n\n"
    ));
    content.raw("        public int OpenCount => _loader.OpenCount;\n\n");
    content.raw_fmt(format_args!(
        "        public IConfigForgeRuntimeDataReader Open(string path) => new ConfigForge{format_name}RuntimeDataReaderAdapter(_loader.OpenReader(path));\n"
    ));
    content.raw("    }\n\n");

    content.raw_fmt(format_args!(
        "    public sealed class ConfigForge{format_name}RuntimeDataReaderAdapter : IConfigForgeRuntimeDataReader\n    {{\n"
    ));
    content.raw_fmt(format_args!(
        "        private readonly {reader_type} _reader;\n\n"
    ));
    content.raw_fmt(format_args!(
        "        public ConfigForge{format_name}RuntimeDataReaderAdapter({reader_type} reader)\n        {{\n            _reader = reader ?? throw new ArgumentNullException(nameof(reader));\n        }}\n\n"
    ));
    content.raw("        public void EnterRequiredField(string name) => _reader.EnterRequiredField(name);\n");
    content.raw("        public bool EnterOptionalField(string name) => _reader.EnterOptionalField(name);\n");
    content.raw("        public void ExitField() => _reader.ExitField();\n");
    content.raw("        public ulong? SchemaRevision() => _reader.SchemaRevision();\n");
    content.raw("        public int ReadRowCount() => _reader.ReadRowCount();\n");
    content.raw("        public void EnterRow(int index) => _reader.EnterRow(index);\n");
    content.raw("        public void ExitRow() => _reader.ExitRow();\n");
    content.raw("        public int ReadListLength() => _reader.ReadListLength();\n");
    content.raw(
        "        public void EnterListElement(int index) => _reader.EnterListElement(index);\n",
    );
    content.raw("        public void ExitListElement() => _reader.ExitListElement();\n");
    content.raw("        public void BeginRecord(int optionalSlotCount) => _reader.BeginRecord(optionalSlotCount);\n");
    content.raw("        public void EndRecord() => _reader.EndRecord();\n");
    content.raw("        public int ReadEnumIndex(IReadOnlyList<string> variants) => _reader.ReadEnumIndex(variants);\n");
    content.raw("        public void EnsureExhausted() => _reader.EnsureExhausted();\n");
    content.raw("        public long ReadInt() => _reader.ReadInt();\n");
    content.raw("        public double ReadFloat() => _reader.ReadFloat();\n");
    content.raw("        public bool ReadBool() => _reader.ReadBool();\n");
    content.raw("        public string ReadString() => _reader.ReadString();\n");
    content.raw("    }\n\n");
}
