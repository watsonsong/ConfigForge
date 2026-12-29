// Paths relative to docs/Design, stable HTML anchors and GitHub Wiki slugs.
export const tasks = [
  {zh:'开始使用', en:'Get started', entries:[
    ['../Manual/README.md', 'design-0', 'Quick-Start'],
    ['../Manual/first-project.md', 'first-project', 'First-Project'],
    ['../Manual/editing.md', 'editing', 'Editing'],
  ]},
  {zh:'定义表与数据', en:'Define game data', entries:[
    ['../Manual/dsl.md', 'dsl', 'DSL'],
    ['03-configuration.md', 'design-3', 'Configuration'],
    ['04-meta-model.md', 'design-4', 'Data-Model'],
    ['08-asset-validation-and-manifest.md', 'design-8', 'Assets'],
  ]},
  {zh:'校验与排错', en:'Validate and diagnose', entries:[
    ['../Manual/errors.md', 'error-codes', 'Errors'],
    ['05-data-validation.md', 'design-5', 'Target-Validation'],
    ['09b-validator-recipes.md', 'design-9b', 'Validation-Recipes'],
    ['09-builtin-validators.md', 'design-9', 'Validators'],
    ['09a-validator-extensions.md', 'design-9a', 'Relations'],
    ['09c-expected-groups.md', 'design-9c', 'Group-Coverage'],
    ['10-designer-validation-report.md', 'design-10', 'Validation-Report'],
  ]},
  {zh:'导出与交付', en:'Export and deliver', entries:[
    ['06-export-cli.md', 'design-6', 'CLI'],
    ['11-schema-doc-generator.md', 'design-11', 'Schema-Docs'],
    ['13-engine-mappings.md', 'design-13', 'Engine-Mappings'],
  ]},
  {zh:'加载与查询', en:'Load and query', entries:[
    ['../Manual/runtime-integration.md', 'runtime', 'Runtime'],
    ['04a-index.md', 'design-4a', 'Indexes'],
    ['../Manual/index-cookbook.md', 'design-cookbook', 'Index-Cookbook'],
    ['../Manual/index-operations.md', 'design-operations', 'Index-Operations'],
  ]},
  {zh:'查参数', en:'Look up options', entries:[
    ['../Manual/parameters.md', 'parameters', 'Parameters'],
  ]},
  {zh:'互动教程', en:'Tutorials', entries:[
    ['../Manual/tutorial/README.md', 'lab-sword', 'Tutorial'],
    ['../Manual/tutorial/indexes.md', 'lab-lookup', 'Index-Tutorial'],
    ['../Manual/tutorial/modeling.md', 'lab-enums', 'Modeling'],
  ]},
];
export const chapters = tasks.slice(0,-1).flatMap(group => group.entries);
export const tutorials = tasks.at(-1).entries;
export const taskStart = page => tasks.find(group => group.entries[0][2] === page);

// Keep the original Markdown headings and published fragment identifiers.
export function navigationTitle(title) {
  return title.replace(/^\d{2}[a-z]?\. (.+?)\s*设计$/, '$1');
}
