(comment) @comment
(string) @string
(number) @number
(operator) @operator
["import" "polymorphic"] @keyword
(declaration kind: _ @keyword name: (identifier) @type)
(section kind: _ @keyword)
(annotation) @attribute
(field name: (identifier) @property)
(field type: (identifier) @type)
(list_type "list" @type element: (identifier) @type)
["<" ">"] @punctuation.bracket
((identifier) @keyword
 (#any-of? @keyword "export" "source" "override_source" "with" "fragment" "primary" "unique" "index" "rules" "validate" "requires" "excludes"))
((identifier) @boolean (#any-of? @boolean "true" "false"))
((identifier) @function . (arguments))
["{" "}" "[" "]" "(" ")"] @punctuation.bracket
[";" ":" "," "."] @punctuation.delimiter
