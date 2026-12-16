// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::{JavaNames, java_vector_reader_suffix};
use crate::Result;
use crate::code_artifact::CodeVectorElementType;
use crate::code_artifact::runtime_interface::{
    REQUIRED_RUNTIME_READER_CONTRACT, RUNTIME_READER_CONTRACT_VERSION,
};
use crate::generator::{CodeEnum, CodeWriterLike};

pub(super) fn render_runtime_contract(
    content: &mut impl CodeWriterLike,
    enums: &[CodeEnum],
    names: &JavaNames,
) -> Result<()> {
    content.raw_fmt(format_args!(
        "    public static final String CONFIG_FORGE_READER_CONTRACT_VERSION = {RUNTIME_READER_CONTRACT_VERSION:?};\n"
    ));
    content.raw_fmt(format_args!(
        "    public static final String REQUIRED_CONFIG_FORGE_READER_CONTRACT = {REQUIRED_RUNTIME_READER_CONTRACT:?};\n\n"
    ));
    content.raw("    public interface ConfigForgeRuntimeDataLoader {\n");
    content.raw("        ConfigForgeRuntimeDataReader open(String path);\n");
    content.raw("    }\n\n");
    content.raw("    public interface ConfigForgeRuntimeDataReader {\n");
    content.raw("        void enterRequiredField(String name);\n");
    content.raw("        boolean enterOptionalField(String name);\n");
    content.raw("        void exitField();\n");
    content.raw("        Long schemaRevision();\n");
    content.raw("        int readRowCount();\n");
    content.raw("        void enterRow(int index);\n");
    content.raw("        void exitRow();\n");
    content.raw("        int readListLength();\n");
    content.raw("        void enterListElement(int index);\n");
    content.raw("        void exitListElement();\n");
    content.raw("        void beginRecord(int optionalSlotCount);\n");
    content.raw("        void endRecord();\n");
    content.raw("        int readEnumIndex(String[] variants);\n");
    content.raw("        void ensureExhausted();\n");
    content.raw("        long readInt();\n");
    content.raw("        double readFloat();\n");
    content.raw("        boolean readBool();\n");
    content.raw("        String readString();\n");
    content.raw("    }\n\n");
    content.raw("    public enum ConfigForgeRuntimeErrorKind {\n        Io,\n        Decode,\n        SchemaMismatch,\n        TypeMismatch,\n        NotFound,\n        Unsupported,\n        InvalidPath\n    }\n\n");
    content.raw(
        "    public static final class ConfigForgeRuntimeException extends RuntimeException {\n",
    );
    content.raw("        private final ConfigForgeRuntimeErrorKind kind;\n");
    content.raw("        public ConfigForgeRuntimeException(String message) { this(ConfigForgeRuntimeErrorKind.Decode, message); }\n");
    content.raw("        public ConfigForgeRuntimeException(String message, Throwable cause) { this(ConfigForgeRuntimeErrorKind.Decode, message, cause); }\n");
    content.raw("        public ConfigForgeRuntimeException(ConfigForgeRuntimeErrorKind kind, String message) { super(message); this.kind = kind; }\n");
    content.raw("        public ConfigForgeRuntimeException(ConfigForgeRuntimeErrorKind kind, String message, Throwable cause) { super(message, cause); this.kind = kind; }\n");
    content.raw("        public ConfigForgeRuntimeErrorKind kind() { return kind; }\n");
    content.raw("        public String code() {\n            switch (kind) {\n                case Io: return \"CF_RT_IO\";\n                case Decode: return \"CF_RT_DECODE\";\n                case SchemaMismatch: return \"CF_RT_SCHEMA_MISMATCH\";\n                case TypeMismatch: return \"CF_RT_TYPE_MISMATCH\";\n                case NotFound: return \"CF_RT_NOT_FOUND\";\n                case Unsupported: return \"CF_RT_UNSUPPORTED\";\n                case InvalidPath: return \"CF_RT_INVALID_PATH\";\n                default: return \"CF_RT_INTERNAL\";\n            }\n        }\n");
    content.raw("    }\n\n");
    content.raw("    private interface ConfigForgeValueReader<T> {\n");
    content.raw("        T read(ConfigForgeRuntimeDataReader reader);\n");
    content.raw("    }\n\n");
    content.raw("    private interface ConfigForgeArrayFactory<T> {\n");
    content.raw("        T[] create(int length);\n");
    content.raw("    }\n\n");
    content.raw("    private static final class ConfigForgeRuntimeReader {\n");
    content.raw("        private ConfigForgeRuntimeReader() {}\n\n");
    content.raw("        static long readIntValue(ConfigForgeRuntimeDataReader reader) { return reader.readInt(); }\n");
    content.raw("        static double readFloatValue(ConfigForgeRuntimeDataReader reader) { return reader.readFloat(); }\n");
    content.raw("        static boolean readBoolValue(ConfigForgeRuntimeDataReader reader) { return reader.readBool(); }\n");
    content.raw("        static String readStringValue(ConfigForgeRuntimeDataReader reader) { return reader.readString(); }\n\n");
    render_builtin_value_readers(content, names);
    content.raw("        static <T extends Comparable<T>> int compareValues(T left, T right) { return left.compareTo(right); }\n\n");
    for code_enum in enums {
        let type_name = names.type_name(&code_enum.name)?;
        content.raw_fmt(format_args!(
            "        static {type_name} {}(ConfigForgeRuntimeDataReader reader) {{\n",
            names.read_enum_function_name(&code_enum.name)?
        ));
        content.raw("            int index = reader.readEnumIndex(new String[] {\n");
        for value in &code_enum.values {
            content.raw_fmt(format_args!("                {:?},\n", value.name));
        }
        content.raw("            });\n            switch (index) {\n");
        for (ordinal, value) in code_enum.values.iter().enumerate() {
            content.raw_fmt(format_args!(
                "                case {ordinal}: return {type_name}.{};\n",
                names.enum_value_name(&value.name)?
            ));
        }
        content.raw_fmt(format_args!(
            "                default: throw new ConfigForgeRuntimeException(\"Unknown {type_name} enum index '\" + index + \"'\");\n"
        ));
        content.raw("            }\n        }\n\n");
    }
    content.raw("        static <T> T readRequiredField(ConfigForgeRuntimeDataReader reader, String name, ConfigForgeValueReader<T> read) {\n");
    content.raw("            reader.enterRequiredField(name);\n");
    content.raw("            try {\n");
    content.raw("                return read.read(reader);\n");
    content.raw("            } catch (RuntimeException error) {\n");
    content.raw("                throw new ConfigForgeRuntimeException(\"Failed to read required field '\" + name + \"'\", error);\n");
    content.raw("            } finally {\n");
    content.raw("                reader.exitField();\n");
    content.raw("            }\n");
    content.raw("        }\n\n");
    content.raw("        static <T> T readOptionalField(ConfigForgeRuntimeDataReader reader, String name, ConfigForgeValueReader<T> read) {\n");
    content.raw("            if (!reader.enterOptionalField(name)) {\n");
    content.raw("                return null;\n");
    content.raw("            }\n");
    content.raw("            try {\n");
    content.raw("                return read.read(reader);\n");
    content.raw("            } catch (RuntimeException error) {\n");
    content.raw("                throw new ConfigForgeRuntimeException(\"Failed to read optional field '\" + name + \"'\", error);\n");
    content.raw("            } finally {\n");
    content.raw("                reader.exitField();\n");
    content.raw("            }\n");
    content.raw("        }\n\n");
    render_runtime_list_reader(content, "long", "readIntList", "readIntValue");
    render_runtime_list_reader(content, "double", "readFloatList", "readFloatValue");
    render_runtime_list_reader(content, "boolean", "readBoolList", "readBoolValue");
    content.raw("        static <T> T[] readObjectList(ConfigForgeRuntimeDataReader reader, ConfigForgeArrayFactory<T> factory, ConfigForgeValueReader<T> read) {\n");
    content.raw("            int length = reader.readListLength();\n");
    content.raw("            T[] values = factory.create(length);\n");
    content.raw("            for (int index = 0; index < length; index++) {\n");
    content.raw("                reader.enterListElement(index);\n");
    content.raw("                try {\n");
    content.raw("                    values[index] = read.read(reader);\n");
    content.raw("                } finally {\n");
    content.raw("                    reader.exitListElement();\n");
    content.raw("                }\n");
    content.raw("            }\n");
    content.raw("            return values;\n");
    content.raw("        }\n");
    content.raw("    }\n\n");
    Ok(())
}

fn render_runtime_list_reader(
    content: &mut impl CodeWriterLike,
    java_type: &str,
    method_name: &str,
    read_method: &str,
) {
    content.raw_fmt(format_args!(
        "        static {java_type}[] {method_name}(ConfigForgeRuntimeDataReader reader) {{\n"
    ));
    content.raw("            int length = reader.readListLength();\n");
    content.raw_fmt(format_args!(
        "            {java_type}[] values = new {java_type}[length];\n"
    ));
    content.raw("            for (int index = 0; index < length; index++) {\n");
    content.raw("                reader.enterListElement(index);\n");
    content.raw("                try {\n");
    content.raw_fmt(format_args!(
        "                    values[index] = {read_method}(reader);\n"
    ));
    content.raw("                } finally {\n");
    content.raw("                    reader.exitListElement();\n");
    content.raw("                }\n");
    content.raw("            }\n");
    content.raw("            return values;\n");
    content.raw("        }\n\n");
}

fn render_builtin_value_readers(content: &mut impl CodeWriterLike, names: &JavaNames) {
    render_color_reader(content, names);
    render_builtin_vector_reader(
        content,
        names,
        2,
        CodeVectorElementType::Float,
        "readFloatValue",
        &["x", "y"],
    );
    render_builtin_vector_reader(
        content,
        names,
        3,
        CodeVectorElementType::Float,
        "readFloatValue",
        &["x", "y", "z"],
    );
    render_builtin_vector_reader(
        content,
        names,
        4,
        CodeVectorElementType::Float,
        "readFloatValue",
        &["x", "y", "z", "w"],
    );
    render_builtin_vector_reader(
        content,
        names,
        2,
        CodeVectorElementType::Int,
        "readFloatValue",
        &["x", "y"],
    );
    render_builtin_vector_reader(
        content,
        names,
        3,
        CodeVectorElementType::Int,
        "readFloatValue",
        &["x", "y", "z"],
    );
    render_builtin_vector_reader(
        content,
        names,
        4,
        CodeVectorElementType::Int,
        "readFloatValue",
        &["x", "y", "z", "w"],
    );
}

fn render_color_reader(content: &mut impl CodeWriterLike, names: &JavaNames) {
    let type_name = names.java_color_type();
    content.raw_fmt(format_args!(
        concat!(
            "        static {type_name} readColorValue(ConfigForgeRuntimeDataReader reader) {{\n",
            "            reader.beginRecord(0);\n",
            "            try {{\n",
            "                return new {type_name}(\n",
            "                    readRequiredField(reader, \"r\", ConfigForgeRuntimeReader::readFloatValue),\n",
            "                    readRequiredField(reader, \"g\", ConfigForgeRuntimeReader::readFloatValue),\n",
            "                    readRequiredField(reader, \"b\", ConfigForgeRuntimeReader::readFloatValue),\n",
            "                    readRequiredField(reader, \"a\", ConfigForgeRuntimeReader::readFloatValue)\n",
            "                );\n",
            "            }} finally {{\n",
            "                reader.endRecord();\n",
            "            }}\n",
            "        }}\n\n",
        ),
        type_name = type_name,
    ));
}

fn render_builtin_vector_reader(
    content: &mut impl CodeWriterLike,
    names: &JavaNames,
    dimension: usize,
    element: CodeVectorElementType,
    read_method: &str,
    fields: &[&str],
) {
    let type_name = names.java_vector_type(dimension, element);
    let reader_suffix = java_vector_reader_suffix(dimension, element);
    content.raw_fmt(format_args!(
        "        static {type_name} read{reader_suffix}Value(ConfigForgeRuntimeDataReader reader) {{\n"
    ));
    content.raw("            reader.beginRecord(0);\n");
    content.raw("            try {\n");
    content.raw_fmt(format_args!("                return new {type_name}(\n"));
    for (index, field) in fields.iter().enumerate() {
        let comma = if index + 1 == fields.len() { "" } else { "," };
        let expression = if matches!(element, CodeVectorElementType::Int) {
            format!(
                "readRequiredField(reader, {field:?}, ConfigForgeRuntimeReader::{read_method}).longValue()"
            )
        } else {
            format!("readRequiredField(reader, {field:?}, ConfigForgeRuntimeReader::{read_method})")
        };
        content.raw_fmt(format_args!("                    {expression}{comma}\n"));
    }
    content.raw("                );\n");
    content.raw("            } finally {\n");
    content.raw("                reader.endRecord();\n");
    content.raw("            }\n");
    content.raw("        }\n\n");
}
