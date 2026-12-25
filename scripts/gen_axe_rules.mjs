// Generates src/accessibility/js/axe-rules.json, the rule metadata of the vendored axe-core.
//
// Usage: node scripts/gen_axe_rules.mjs <unpacked axe-core npm package>
//
// Run it whenever src/accessibility/js/axe.min.js is replaced; a unit test compares the versions.
// Only rules the audit can run are listed: no experimental, deprecated or AAA-only rules.
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';

const dir = process.argv[2];
if (!dir) {
  console.error('Usage: node scripts/gen_axe_rules.mjs <unpacked axe-core npm package>');
  process.exit(1);
}
const axe = createRequire(import.meta.url)(resolve(dir, 'axe.js'));
const RUN = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22a', 'wcag22aa', 'best-practice'];
const rules = axe
  .getRules()
  .filter((r) => r.tags.some((t) => RUN.includes(t)))
  .filter((r) => !r.tags.includes('experimental') && !r.tags.includes('deprecated'))
  .map((r) => ({
    id: r.ruleId,
    help: r.help,
    url: r.helpUrl.replace(/\?.*$/, ''),
    tags: r.tags.filter((t) => RUN.includes(t) || /^wcag\d{3,4}$/.test(t))
  }));
const version = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8')).version;
const lines = rules.map((r) => '    ' + JSON.stringify(r)).join(',\n');
writeFileSync(
  new URL('../src/accessibility/js/axe-rules.json', import.meta.url),
  `{\n  "version": ${JSON.stringify(version)},\n  "rules": [\n${lines}\n  ]\n}\n`
);
console.log(`${rules.length} rules of axe-core ${version}`);
