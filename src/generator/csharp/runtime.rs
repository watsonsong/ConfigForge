// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::CSharpNames;
use crate::Result;
use crate::code_artifact::runtime_interface::{
    REQUIRED_RUNTIME_READER_CONTRACT, RUNTIME_READER_CONTRACT_VERSION,
};
use crate::generator::{CodeEnum, CodeWriterLike};

pub(super) fn render_runtime_contract(
    content: &mut impl CodeWriterLike,
    enums: &[CodeEnum],
    names: &CSharpNames,
) -> Result<()> {
    content.raw("    public static class ConfigForgeRuntimeContract\n    {\n");
    content.raw_fmt(format_args!(
        "        public const string ConfigForgeReaderContractVersion = {RUNTIME_READER_CONTRACT_VERSION:?};\n"
    ));
    content.raw_fmt(format_args!(
        "        public const string RequiredConfigForgeReaderContract = {REQUIRED_RUNTIME_READER_CONTRACT:?};\n"
    ));
    content.raw("    }\n\n");
    content.raw("    public interface IConfigForgeRuntimeDataLoader\n    {\n");
    content.raw("        IConfigForgeRuntimeDataReader Open(string path);\n");
    content.raw("    }\n\n");
    content.raw("    public interface IConfigForgeRuntimeDataReader\n    {\n");
    content.raw("        void EnterRequiredField(string name);\n");
    content.raw("        bool EnterOptionalField(string name);\n");
    content.raw("        void ExitField();\n");
    content.raw("        ulong? SchemaRevision();\n");
    content.raw("        int ReadRowCount();\n");
    content.raw("        void EnterRow(int index);\n");
    content.raw("        void ExitRow();\n");
    content.raw("        int ReadListLength();\n");
    content.raw("        void EnterListElement(int index);\n");
    content.raw("        void ExitListElement();\n");
    content.raw("        void BeginRecord(int optionalSlotCount);\n");
    content.raw("        void EndRecord();\n");
    content.raw("        int ReadEnumIndex(IReadOnlyList<string> variants);\n");
    content.raw("        void EnsureExhausted();\n");
    content.raw("        long ReadInt();\n");
    content.raw("        double ReadFloat();\n");
    content.raw("        bool ReadBool();\n");
    content.raw("        string ReadString();\n");
    content.raw("    }\n\n");
    content.raw("    public enum ConfigForgeRuntimeErrorKind\n    {\n        Io,\n        Decode,\n        SchemaMismatch,\n        TypeMismatch,\n        NotFound,\n        Unsupported,\n        InvalidPath,\n    }\n\n");
    content.raw("    public sealed class ConfigForgeRuntimeException : Exception\n    {\n");
    content.raw("        public ConfigForgeRuntimeException(string message) : this(ConfigForgeRuntimeErrorKind.Decode, message) { }\n");
    content.raw("        public ConfigForgeRuntimeException(ConfigForgeRuntimeErrorKind kind, string message) : base(message) { Kind = kind; }\n");
    content.raw("        public ConfigForgeRuntimeErrorKind Kind { get; }\n");
    content.raw("        public string Code => Kind switch\n        {\n            ConfigForgeRuntimeErrorKind.Io => \"CF_RT_IO\",\n            ConfigForgeRuntimeErrorKind.Decode => \"CF_RT_DECODE\",\n            ConfigForgeRuntimeErrorKind.SchemaMismatch => \"CF_RT_SCHEMA_MISMATCH\",\n            ConfigForgeRuntimeErrorKind.TypeMismatch => \"CF_RT_TYPE_MISMATCH\",\n            ConfigForgeRuntimeErrorKind.NotFound => \"CF_RT_NOT_FOUND\",\n            ConfigForgeRuntimeErrorKind.Unsupported => \"CF_RT_UNSUPPORTED\",\n            ConfigForgeRuntimeErrorKind.InvalidPath => \"CF_RT_INVALID_PATH\",\n            _ => \"CF_RT_INTERNAL\",\n        };\n");
    content.raw("        public string? Path { get; init; }\n");
    content.raw("    }\n\n");
    render_builtin_value_types(content);
    content.raw("    internal static class ConfigForgeRuntimeReader\n    {\n");
    content.raw("        public static long ReadIntValue(IConfigForgeRuntimeDataReader reader) => reader.ReadInt();\n");
    content.raw("        public static double ReadFloatValue(IConfigForgeRuntimeDataReader reader) => reader.ReadFloat();\n");
    content.raw("        public static bool ReadBoolValue(IConfigForgeRuntimeDataReader reader) => reader.ReadBool();\n");
    content.raw("        public static string ReadStringValue(IConfigForgeRuntimeDataReader reader) => reader.ReadString();\n\n");
    render_builtin_value_read_helpers(content);
    for code_enum in enums {
        let type_name = names.type_name(&code_enum.name)?;
        content.raw_fmt(format_args!(
            "        public static {type_name} Read{type_name}Value(IConfigForgeRuntimeDataReader reader)\n        {{\n            var index = reader.ReadEnumIndex(new[]\n            {{\n"
        ));
        for value in &code_enum.values {
            content.raw_fmt(format_args!("                {:?},\n", value.name));
        }
        content.raw("            });\n            return index switch\n            {\n");
        for (ordinal, value) in code_enum.values.iter().enumerate() {
            content.raw_fmt(format_args!(
                "                {ordinal} => {}.{},\n",
                type_name,
                names.enum_value_name(&value.name)?
            ));
        }
        content.raw_fmt(format_args!(
            "                _ => throw new ConfigForgeRuntimeException($\"Unknown {type_name} enum index '{{index}}'\"),\n            }};\n        }}\n\n"
        ));
    }
    content.raw("        public static T ReadRequiredField<T>(IConfigForgeRuntimeDataReader reader, string name, Func<IConfigForgeRuntimeDataReader, T> read)\n        {\n            reader.EnterRequiredField(name);\n            try\n            {\n                return read(reader);\n            }\n            finally\n            {\n                reader.ExitField();\n            }\n        }\n\n");
    content.raw("        public static T? ReadOptionalClassField<T>(IConfigForgeRuntimeDataReader reader, string name, Func<IConfigForgeRuntimeDataReader, T> read) where T : class\n        {\n            if (!reader.EnterOptionalField(name))\n            {\n                return null;\n            }\n            try\n            {\n                return read(reader);\n            }\n            finally\n            {\n                reader.ExitField();\n            }\n        }\n\n");
    content.raw("        public static T? ReadOptionalStructField<T>(IConfigForgeRuntimeDataReader reader, string name, Func<IConfigForgeRuntimeDataReader, T> read) where T : struct\n        {\n            if (!reader.EnterOptionalField(name))\n            {\n                return null;\n            }\n            try\n            {\n                return read(reader);\n            }\n            finally\n            {\n                reader.ExitField();\n            }\n        }\n\n");
    content.raw("        public static T[] ReadListValue<T>(IConfigForgeRuntimeDataReader reader, Func<IConfigForgeRuntimeDataReader, T> read)\n        {\n            var length = reader.ReadListLength();\n            var values = new T[length];\n            for (var index = 0; index < length; index++)\n            {\n                reader.EnterListElement(index);\n                try\n                {\n                    values[index] = read(reader);\n                }\n                finally\n                {\n                    reader.ExitListElement();\n                }\n            }\n            return values;\n        }\n");
    content.raw("\n        public static int LowerBound<TKey>((TKey Key, int RowIndex)[] entries, TKey key)\n        {\n            var comparer = Comparer<TKey>.Default;\n            var low = 0;\n            var high = entries.Length;\n            while (low < high)\n            {\n                var mid = low + ((high - low) / 2);\n                if (comparer.Compare(entries[mid].Key, key) < 0)\n                {\n                    low = mid + 1;\n                }\n                else\n                {\n                    high = mid;\n                }\n            }\n            return low;\n        }\n\n");
    content.raw("        public static int UpperBound<TKey>((TKey Key, int RowIndex)[] entries, TKey key)\n        {\n            var comparer = Comparer<TKey>.Default;\n            var low = 0;\n            var high = entries.Length;\n            while (low < high)\n            {\n                var mid = low + ((high - low) / 2);\n                if (comparer.Compare(entries[mid].Key, key) <= 0)\n                {\n                    low = mid + 1;\n                }\n                else\n                {\n                    high = mid;\n                }\n            }\n            return low;\n        }\n");
    content.raw("    }\n\n");
    Ok(())
}

fn render_builtin_value_types(content: &mut impl CodeWriterLike) {
    content.raw("    public readonly struct ConfigForgeColor\n    {\n        public ConfigForgeColor(double r, double g, double b, double a)\n        {\n            R = r;\n            G = g;\n            B = b;\n            A = a;\n        }\n\n        public double R { get; }\n        public double G { get; }\n        public double B { get; }\n        public double A { get; }\n    }\n\n");
    for dimension in 2..=4 {
        render_vector_value_type(content, dimension, false);
        render_vector_value_type(content, dimension, true);
    }
}

fn render_vector_value_type(content: &mut impl CodeWriterLike, dimension: usize, int_vector: bool) {
    let suffix = if int_vector { "Int" } else { "" };
    let value_type = if int_vector { "long" } else { "double" };
    let type_name = format!("ConfigForgeVector{dimension}{suffix}");
    let parameters = (0..dimension)
        .map(|index| format!("{value_type} v{}", index + 1))
        .collect::<Vec<_>>()
        .join(", ");
    content.raw_fmt(format_args!(
        "    public readonly struct {type_name}\n    {{\n        public {type_name}({parameters})\n        {{\n"
    ));
    for index in 0..dimension {
        let property = ["X", "Y", "Z", "W"][index];
        content.raw_fmt(format_args!("            {property} = v{};\n", index + 1));
    }
    content.raw("        }\n\n");
    for index in 0..dimension {
        let property = ["X", "Y", "Z", "W"][index];
        content.raw_fmt(format_args!(
            "        public {value_type} {property} {{ get; }}\n"
        ));
    }
    content.raw("    }\n\n");
}

fn render_builtin_value_read_helpers(content: &mut impl CodeWriterLike) {
    content.raw("        public static ConfigForgeColor ReadColorValue(IConfigForgeRuntimeDataReader reader)\n        {\n            return ReadColorValue(reader, (r, g, b, a) => new ConfigForgeColor(r, g, b, a));\n        }\n\n        public static T ReadColorValue<T>(IConfigForgeRuntimeDataReader reader, Func<double, double, double, double, T> create)\n        {\n            reader.BeginRecord(0);\n            try\n            {\n                var r = ReadRequiredField(reader, \"r\", ReadFloatValue);\n                var g = ReadRequiredField(reader, \"g\", ReadFloatValue);\n                var b = ReadRequiredField(reader, \"b\", ReadFloatValue);\n                var a = ReadRequiredField(reader, \"a\", ReadFloatValue);\n                return create(r, g, b, a);\n            }\n            finally\n            {\n                reader.EndRecord();\n            }\n        }\n\n");
    for dimension in 2..=4 {
        render_vector_read_helper(content, dimension, false);
        render_vector_read_helper(content, dimension, true);
    }
}

fn render_vector_read_helper(
    content: &mut impl CodeWriterLike,
    dimension: usize,
    int_vector: bool,
) {
    let suffix = if int_vector { "Int" } else { "" };
    let type_name = format!("ConfigForgeVector{dimension}{suffix}");
    let helper_name = format!("Read{type_name}Value");
    let fallback_args = (0..dimension)
        .map(|index| {
            if int_vector {
                format!("(long)v{}", index + 1)
            } else {
                format!("v{}", index + 1)
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let generic_type = std::iter::repeat_n("double", dimension)
        .chain(std::iter::once("T"))
        .collect::<Vec<_>>()
        .join(", ");
    let component_reads = (0..dimension)
        .map(|index| {
            format!(
                "                var v{} = ReadRequiredField(reader, components[{}], ReadFloatValue);\n",
                index + 1,
                index
            )
        })
        .collect::<String>();
    let create_args = (0..dimension)
        .map(|index| format!("v{}", index + 1))
        .collect::<Vec<_>>()
        .join(", ");
    content.raw_fmt(format_args!(
        "        public static {type_name} {helper_name}(IConfigForgeRuntimeDataReader reader, IReadOnlyList<string> components)\n        {{\n            return {helper_name}(reader, components, ({create_args}) => new {type_name}({fallback_args}));\n        }}\n\n        public static T {helper_name}<T>(IConfigForgeRuntimeDataReader reader, IReadOnlyList<string> components, Func<{generic_type}> create)\n        {{\n            if (components.Count != {dimension})\n            {{\n                throw new ConfigForgeRuntimeException(\"Vector component count mismatch.\");\n            }}\n            reader.BeginRecord(0);\n            try\n            {{\n{component_reads}                return create({create_args});\n            }}\n            finally\n            {{\n                reader.EndRecord();\n            }}\n        }}\n\n"
    ));
}
