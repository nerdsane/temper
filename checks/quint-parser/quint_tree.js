// Quint's own parser, phase 1 (text to tree), on each input in a file: one line each in the output file,
// `R` for a refusal, `W` for a refusal only for a reserved word used as a name, and `A` and the tree for
// an accept. The tree loses its ids and has its keys in order, so that `compare.rs` can print ours the same
// way. Usage: node quint_tree.js <quint package> <in> <out>
'use strict';
const fs = require('fs');
const path = require('path');

const [, , quint, inputs, outputs] = process.argv;
// The parser logs to these while it recovers from an error, and that says nothing about its verdict.
console.debug = console.error = console.log = () => {};
const frontend = require(path.join(quint, 'dist/src/parsing/quintParserFrontend.js'));
const { newIdGenerator } = require(path.join(quint, 'dist/src/idGenerator.js'));

function plain(value) {
  if (typeof value === 'bigint') return value.toString();
  if (Array.isArray(value)) return value.map(plain);
  if (value === null || typeof value !== 'object') return value;
  const out = {};
  for (const key of Object.keys(value).sort()) {
    if (key !== 'id' && value[key] !== undefined) out[key] = plain(value[key]);
  }
  // `q::debug(e)` puts the text of the call first, which only the source can say.
  if (out.opcode === 'q::debug' && out.args.length === 2 && out.args[0].kind === 'str') out.args[0].value = '';
  return out;
}

function verdict(text) {
  try {
    const parsed = frontend.parsePhase1fromText(newIdGenerator(), text, 'input');
    if (parsed.errors.length > 0) {
      return parsed.errors.every(error => error.message.startsWith('Reserved keyword')) ? 'W' : 'R';
    }
    // The two generated names end in an id.
    return 'A' + JSON.stringify(plain(parsed.modules)).replace(/quint(TupledLambdaParam|DestructTemp)\d+/g, 'quint$1');
  } catch (thrown) {
    return 'R';
  }
}

const all = fs.readFileSync(inputs);
const out = fs.openSync(outputs, 'w');
let at = 0;
while (at < all.length) {
  const newline = all.indexOf(10, at);
  const end = newline + 1 + Number(all.toString('latin1', at, newline));
  fs.writeSync(out, verdict(all.toString('utf8', newline + 1, end)) + '\n');
  at = end;
}
fs.closeSync(out);
