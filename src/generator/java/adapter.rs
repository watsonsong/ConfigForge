// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::generator::CodeWriterLike;

pub(super) fn render_standard_runtime_adapters(
    content: &mut impl CodeWriterLike,
    formats: Option<&[String]>,
) {
    let enabled = |name: &str| formats.is_none_or(|list| list.iter().any(|value| value == name));
    if enabled("json") {
        render_java_standard_runtime_adapter(
            content,
            "Json",
            "configforge.runtime.json.ConfigForgeJsonRuntimeDataLoader",
            "configforge.runtime.json.ConfigForgeJsonRuntimeDataReader",
            "configforge-jdk-json",
            "limited",
        );
    }
    if enabled("messagepack") {
        render_java_standard_runtime_adapter(
            content,
            "MessagePack",
            "configforge.runtime.messagepack.ConfigForgeMessagePackRuntimeDataLoader",
            "configforge.runtime.messagepack.ConfigForgeMessagePackRuntimeDataReader",
            "configforge-jdk-messagepack-subset",
            "limited",
        );
    }
    if enabled("bin") {
        render_java_standard_runtime_adapter(
            content,
            "Binary",
            "configforge.runtime.binary.ConfigForgeBinaryRuntimeDataLoader",
            "configforge.runtime.binary.ConfigForgeBinaryRuntimeDataReader",
            "configforge-binary",
            "stable",
        );
    }
}

fn render_java_standard_runtime_adapter(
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
        "    public static final class ConfigForge{format_name}RuntimeDataLoaderAdapter implements ConfigForgeRuntimeDataLoader {{\n"
    ));
    content.raw_fmt(format_args!(
        "        private final {loader_type} loader;\n\n"
    ));
    content.raw_fmt(format_args!(
        "        public ConfigForge{format_name}RuntimeDataLoaderAdapter(java.nio.file.Path root) {{\n            this(new {loader_type}(root));\n        }}\n\n"
    ));
    content.raw_fmt(format_args!(
        "        public ConfigForge{format_name}RuntimeDataLoaderAdapter({loader_type} loader) {{\n            if (loader == null) {{ throw new ConfigForgeRuntimeException(\"runtime loader is required\"); }}\n            this.loader = loader;\n        }}\n\n"
    ));
    content.raw("        public int openCount() { return loader.getOpenCount(); }\n\n");
    content.raw_fmt(format_args!(
        "        public ConfigForgeRuntimeDataReader open(String path) {{ return new ConfigForge{format_name}RuntimeDataReaderAdapter(loader.openReader(path)); }}\n"
    ));
    content.raw("    }\n\n");

    content.raw_fmt(format_args!(
        "    public static final class ConfigForge{format_name}RuntimeDataReaderAdapter implements ConfigForgeRuntimeDataReader {{\n"
    ));
    content.raw_fmt(format_args!(
        "        private final {reader_type} reader;\n\n"
    ));
    content.raw_fmt(format_args!(
        "        public ConfigForge{format_name}RuntimeDataReaderAdapter({reader_type} reader) {{\n            if (reader == null) {{ throw new ConfigForgeRuntimeException(\"runtime reader is required\"); }}\n            this.reader = reader;\n        }}\n\n"
    ));
    content.raw("        public void enterRequiredField(String name) { reader.enterRequiredField(name); }\n");
    content.raw("        public boolean enterOptionalField(String name) { return reader.enterOptionalField(name); }\n");
    content.raw("        public void exitField() { reader.exitField(); }\n");
    content.raw("        public Long schemaRevision() { return reader.schemaRevision(); }\n");
    content.raw("        public int readRowCount() { return reader.readRowCount(); }\n");
    content.raw("        public void enterRow(int index) { reader.enterRow(index); }\n");
    content.raw("        public void exitRow() { reader.exitRow(); }\n");
    content.raw("        public int readListLength() { return reader.readListLength(); }\n");
    content.raw(
        "        public void enterListElement(int index) { reader.enterListElement(index); }\n",
    );
    content.raw("        public void exitListElement() { reader.exitListElement(); }\n");
    content.raw("        public void beginRecord(int optionalSlotCount) { reader.beginRecord(optionalSlotCount); }\n");
    content.raw("        public void endRecord() { reader.endRecord(); }\n");
    content.raw("        public int readEnumIndex(String[] variants) { return reader.readEnumIndex(variants); }\n");
    content.raw("        public void ensureExhausted() { reader.ensureExhausted(); }\n");
    content.raw("        public long readInt() { return reader.readInt(); }\n");
    content.raw("        public double readFloat() { return reader.readFloat(); }\n");
    content.raw("        public boolean readBool() { return reader.readBool(); }\n");
    content.raw("        public String readString() { return reader.readString(); }\n");
    content.raw("    }\n\n");
}
