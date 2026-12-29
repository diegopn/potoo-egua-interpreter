// Run with the official v1.3.16 checkout as the first argument.
import { readFileSync } from 'node:fs';
import { inspect } from 'node:util';
import { resolve } from 'node:path';
import { pathToFileURL, fileURLToPath } from 'node:url';

const checkout = process.argv[2];
if (!checkout || JSON.parse(readFileSync(resolve(checkout, 'package.json'), 'utf8')).version !== '1.3.16') {
  throw new Error('Informe o diretório da versão oficial 1.3.16.');
}
const { default: Egua } = await import(pathToFileURL(resolve(checkout, 'src/egua.js')));

let state = 42n;
const mask = (1n << 64n) - 1n;
Math.random = () => {
  state = (state + 0x9e3779b97f4a7c15n) & mask;
  let bits = ((state ^ (state >> 30n)) * 0xbf58476d1ce4e5b9n) & mask;
  bits = ((bits ^ (bits >> 27n)) * 0x94d049bb133111ebn) & mask;
  return Number((bits ^ (bits >> 31n)) >> 11n) / 9007199254740992;
};

// Keep list output on one line, matching the host's display format.
function format(value) {
  if (Array.isArray(value)) return value.length ? '[ ' + value.map(format).join(', ') + ' ]' : '[]';
  if (typeof value === 'string') {
    const quote = value.includes("'") && !value.includes('"') ? '"' : "'";
    return quote + [...value].map(c => ({
      '\n': '\\n', '\r': '\\r', '\t': '\\t', '\\': '\\\\'
    })[c] ?? (c === quote ? '\\' + c : c)).join('') + quote;
  }
  return inspect(value, { compact: true, breakLength: Infinity });
}

const log = console.log;
console.log = (...values) => log(...values.map(value => Array.isArray(value) ? format(value) : value));
new Egua().runfile(fileURLToPath(new URL('./tests.egua', import.meta.url)));
