// The pinned Quint's reading of each file in a list: whether it refuses it, and for each top-level definition
// its type and what state it reads and updates, in the one form `compare.rs` prints v2's in.
// Usage: node quint_types.js <quint package> <file of paths, one a line> <out>
// A line of the output is `F\t<path>\t<accepted|refused>\t<stage>\t<first error>` or
// `D\t<module>\t<name>\t<type>\t<reads>\t<updates>`, a definition of the file before it.
'use strict';
const fs = require('fs');
const path = require('path');

const [, , quint, list, output] = process.argv;
console.debug = console.error = console.log = () => {};
const frontend = require(path.join(quint, 'dist/src/parsing/quintParserFrontend.js'));
const { newIdGenerator } = require(path.join(quint, 'dist/src/idGenerator.js'));
const { fileSourceResolver } = require(path.join(quint, 'dist/src/parsing/sourceResolver.js'));
const { analyzeModules } = require(path.join(quint, 'dist/src/quintAnalyzer.js'));
const { inlineTypeAliases } = require(path.join(quint, 'dist/src/types/aliasInliner.js'));

function rowFields(row) {
  const fields = new Map();
  let at = row;
  let tail = '';
  while (at) {
    if (at.kind === 'row') {
      for (const field of at.fields) fields.set(field.fieldName, field.fieldType);
      at = at.other;
    } else {
      if (at.kind === 'var') tail = at.name;
      at = null;
    }
  }
  return { fields, tail };
}

function show(type, names) {
  const named = key => {
    if (!names.has(key)) names.set(key, 'v' + names.size);
    return names.get(key);
  };
  const row = fields => {
    const { fields: all, tail } = rowFields(fields);
    const labels = [...all.keys()].sort();
    const parts = labels.map(label => label + ':' + show(all.get(label), names));
    return parts.join(',') + (tail ? '|' + named('row ' + tail) : '');
  };
  switch (type.kind) {
    case 'int': return 'int';
    case 'bool': return 'bool';
    case 'str': return 'str';
    case 'var': return named(type.name);
    case 'const': return type.name;
    case 'set': return 'Set[' + show(type.elem, names) + ']';
    case 'list': return 'List[' + show(type.elem, names) + ']';
    case 'fun': return '(' + show(type.arg, names) + '->' + show(type.res, names) + ')';
    case 'oper': return '(' + type.args.map(arg => show(arg, names)).join(',') + ')=>' + show(type.res, names);
    case 'tup': {
      const { fields } = rowFields(type.fields);
      const items = [...fields.keys()].sort((a, b) => Number(a) - Number(b));
      return '(' + items.map(item => show(fields.get(item), names)).join(',') + ')';
    }
    case 'rec': return '{' + row(type.fields) + '}';
    // A sum with one variant, whose constructor leaves its row open in Quint's table whatever an annotation says.
    case 'sum': {
      const { fields, tail } = rowFields(type.fields);
      if (fields.size === 1 && tail) return '<' + row({ kind: 'row', fields: type.fields.fields, other: { kind: 'empty' } }) + '>';
      return '<' + row(type.fields) + '>';
    }
    default: return '?' + type.kind;
  }
}

function concreteNames(entity, into) {
  if (!entity) return;
  if (entity.kind === 'concrete') for (const variable of entity.stateVariables) into.add(variable.name);
  if (entity.kind === 'union') for (const inner of entity.entities) concreteNames(inner, into);
}

function effectNames(effect, reads, updates) {
  if (!effect) return;
  if (effect.kind === 'concrete') {
    for (const component of effect.components) {
      if (component.kind === 'read' || component.kind === 'temporal') concreteNames(component.entity, reads);
      if (component.kind === 'update') concreteNames(component.entity, updates);
    }
  }
  if (effect.kind === 'arrow') {
    for (const parameter of effect.params) effectNames(parameter, reads, updates);
    effectNames(effect.result, reads, updates);
  }
}

function read(file) {
  const out = [];
  const say = (accepted, stage, error) => out.unshift(['F', file, accepted, stage, error].join('\t'));
  const text = fs.readFileSync(file, 'utf8');
  const idGen = newIdGenerator();
  let parsed;
  try {
    const first = frontend.parsePhase1fromText(idGen, text, file);
    const resolver = fileSourceResolver(new Map([[file, text]]));
    const main = resolver.lookupPath(path.dirname(file), path.basename(file));
    const second = frontend.parsePhase2sourceResolution(idGen, resolver, main, first);
    parsed = frontend.parsePhase4toposort(frontend.parsePhase3importAndNameResolution(second));
  } catch (thrown) {
    say('refused', 'parsing', String(thrown).slice(0, 200));
    return out;
  }
  if (parsed.errors.length > 0) {
    say('refused', 'parsing', String(parsed.errors[0].message).split('\n')[0]);
    return out;
  }
  const [errors, analysis] = analyzeModules(parsed.table, parsed.modules);
  if (errors.length > 0) {
    say('refused', 'typechecking', String(errors[0].message).split('\n')[0]);
    return out;
  }
  say('accepted', 'typechecking', '');
  const inlined = inlineTypeAliases(parsed.modules, parsed.table, analysis);
  for (const module of inlined.modules) {
    for (const declaration of module.declarations) {
      if (declaration.kind !== 'def') continue;
      const scheme = inlined.analysisOutput.types.get(declaration.id);
      const effect = analysis.effects.get(declaration.id);
      if (!scheme || !effect) continue;
      const reads = new Set();
      const updates = new Set();
      effectNames(effect.effect, reads, updates);
      out.push(['D', module.name, declaration.name, show(scheme.type, new Map()), [...reads].sort().join(','), [...updates].sort().join(',')].join('\t'));
    }
  }
  return out;
}

const out = fs.openSync(output, 'w');
for (const file of fs.readFileSync(list, 'utf8').split('\n').filter(line => line)) {
  for (const line of read(file)) fs.writeSync(out, line + '\n');
}
fs.closeSync(out);
