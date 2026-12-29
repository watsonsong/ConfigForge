# ConfigForge CFS

Open a ConfigForge `.cfs` file or select **ConfigForge CFS** as the language.
Use Ctrl+Space to insert a declaration such as `collection`. Tab moves between
placeholders. Toggle line comments with the editor's Toggle Line Comment command.

This extension provides TextMate highlighting, folding, bracket pairs and snippets.

In a trusted workspace, add a matching ConfigForge CLI to PATH or set
`configforge.languageServer.path` to its absolute path. Open a CFS file to
start `config-forge lsp --stdio`. Try typing a field type after a colon,
or a comma inside `@range(1, 10)`. Diagnostics, local enum and struct
completion, signature help and the document outline work on unsaved edits.

Set `configforge.languageServer.enabled` to false for static features only.
Static features also work without a compatible CLI. The server only inspects
the open CFS text. Validate imports and data with the CLI dry run.
