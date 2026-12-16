// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::JavaNames;
use crate::Result;
use crate::generator::{
    CodeField, CodeTypeRef, CodeWriterLike, I18nFunctionReturn, I18nMode, I18nOptions,
};

pub(super) fn render_java_i18n_import(content: &mut impl CodeWriterLike, i18n: &I18nOptions) {
    if !matches!(i18n.mode, I18nMode::GlobalFunction) {
        return;
    }
    if let Some(java_import) = i18n.java_import.as_deref() {
        let trimmed = java_import.trim();
        if trimmed.starts_with("import ") {
            content.raw(trimmed);
            if !trimmed.ends_with(';') {
                content.raw(";");
            }
            content.newline();
        } else {
            content.raw_fmt(format_args!("import {trimmed};\n"));
        }
    }
}

pub(super) fn render_java_i18n_prelude(content: &mut impl CodeWriterLike, i18n: &I18nOptions) {
    if matches!(i18n.mode, I18nMode::Generic) {
        content.raw(
            "    public interface TextTranslator {\n        String translate(String context, String text);\n    }\n\n",
        );
    }
}

pub(super) fn render_java_text_helpers(
    content: &mut impl CodeWriterLike,
    context_prefix: &str,
    fields: &[CodeField],
    names: &JavaNames,
    i18n: &I18nOptions,
) -> Result<()> {
    for field in fields
        .iter()
        .filter(|field| matches!(field.code_type, CodeTypeRef::Text))
    {
        let function_name = names.text_function_name(&field.name)?;
        let field_name = names.field_name(&field.name)?;
        let context = format!("{context_prefix}.{}", field.name);
        match i18n.mode {
            I18nMode::Generic if field.required => {
                content.raw_fmt(format_args!(
                    "\n        public String {function_name}(TextTranslator translator) {{\n            String translated = translator.translate({context:?}, {field_name});\n            return translated != null ? translated : {field_name};\n        }}\n"
                ));
            }
            I18nMode::Generic => {
                content.raw_fmt(format_args!(
                    "\n        public String {function_name}(TextTranslator translator) {{\n            if ({field_name} == null) {{\n                return null;\n            }}\n            String translated = translator.translate({context:?}, {field_name});\n            return translated != null ? translated : {field_name};\n        }}\n"
                ));
            }
            I18nMode::GlobalFunction if field.required => {
                content.raw_fmt(format_args!(
                    "\n        public String {function_name}() {{\n            {statement}\n        }}\n",
                    statement = java_global_i18n_statement(i18n, &context, &field_name, &field_name)
                ));
            }
            I18nMode::GlobalFunction => {
                content.raw_fmt(format_args!(
                    "\n        public String {function_name}() {{\n            if ({field_name} == null) {{\n                return null;\n            }}\n            {statement}\n        }}\n",
                    statement = java_global_i18n_statement(i18n, &context, &field_name, &field_name)
                ));
            }
        }
    }
    Ok(())
}

fn java_global_i18n_statement(
    i18n: &I18nOptions,
    context: &str,
    msgid_expr: &str,
    fallback_expr: &str,
) -> String {
    let function = i18n.function.as_deref().expect("global i18n function");
    match i18n.returns {
        I18nFunctionReturn::String => format!("return {function}({context:?}, {msgid_expr});"),
        I18nFunctionReturn::Optional => format!(
            "String translated = {function}({context:?}, {msgid_expr});\n            return translated != null ? translated : {fallback_expr};"
        ),
    }
}
