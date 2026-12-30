// SPDX-License-Identifier: Apache-2.0
// Parse declarations and balanced expressions during editing. The Rust frontend
// owns validation, including which members may appear inside each block.
module.exports = grammar({
  name: 'cfs',
  extras: $ => [/\s/, $.comment],
  word: $ => $.identifier,
  rules: {
    source_file: $ => repeat(choice($.import, $.declaration, $.section)),
    import: $ => seq('import', $.string, ';'),
    declaration: $ => seq(optional('polymorphic'),
      field('kind', choice('struct', 'enum', 'object', 'table', 'collection', 'target', 'asset_kind')),
      field('name', $.identifier), $.block),
    section: $ => seq(field('kind', choice('project', 'assets', 'defaults')), $.block),
    block: $ => seq('{', repeat($._element), '}'),
    arguments: $ => seq('(', repeat($._element), ')'),
    array: $ => seq('[', repeat($._element), ']'),
    _element: $ => choice($.block, $.arguments, $.array, $.annotation, $.field,
      $.identifier, $.number, $.string, $.operator, '.', ';', ','),
    field: $ => seq(field('name', $.identifier), ':', field('type', choice($.identifier, $.list_type))),
    list_type: $ => seq('list', '<', field('element', $.identifier), '>'),
    annotation: $ => seq('@', $.identifier),
    operator: _ => choice('=', '==', '!=', '<', '>', '<=', '>=', '+', '*'),
    identifier: _ => /[_\p{Alphabetic}][_\p{Alphabetic}\p{N}]*/,
    number: _ => /-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?/,
    string: _ => /"([^"\\\r\n]|\\.)*"/,
    comment: _ => token(seq('//', /[^\n]*/)),
  },
});
