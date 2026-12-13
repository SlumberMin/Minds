import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempDisposableSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { formatDesignSystem } from './design-tokens.mjs';
import * as importer from './import-design-system.mjs';

const config = `
  throw new Error('Tailwind configs must never run');
  export default {
    theme: {
      colors: { brand: { DEFAULT: '#abc' }, dynamic: pickColor(1, 2) },
      extend: { colors: { accent: '#fed' }, spacing: { sm: 'var(--gap)', large: scale(3) } }
    }
  };
`;

test('the original entry exposes the static parser and keeps its sentinel private', () => {
  assert.deepEqual(Object.keys(importer), [
    'discoverSources', 'importDesignSystem', 'parseTailwindTheme', 'slugName',
  ]);
  const theme = importer.parseTailwindTheme(config);
  assert.equal(theme.colors[0].brand.DEFAULT, '#abc');
  assert.equal(theme.colors[1].accent, '#fed');
  assert.deepEqual(theme.skipped, ['theme.colors.dynamic', 'theme.extend.spacing.large']);
});

test('the importer resolves CSS variables and reports each skipped expression once', () => {
  using fixture = mkdtempDisposableSync(join(import.meta.dirname, '.import-test-'));
  const root = fixture.path;
  writeFileSync(join(root, 'theme.css'), ':root { --gap: 8px; }');
  writeFileSync(join(root, 'tailwind.config.ts'), config);
  const files = importer.discoverSources(root);
  const { system, report } = importer.importDesignSystem(root, files, 'demo');
  assert.deepEqual(system.colors.map(({ token }) => token), ['brand', 'accent']);
  assert.equal(system.spacing.find(({ token }) => token === 'spacing-sm').value, '8px');
  assert.deepEqual(report.skipped, [
    'tailwind.config.ts: theme.colors.dynamic (not a static literal; not executed)',
    'tailwind.config.ts: theme.extend.spacing.large (not a static literal; not executed)',
  ]);

  const entry = join(import.meta.dirname, 'import-design-system.mjs');
  const cli = spawnSync(process.execPath, [entry, root, '--name', 'Demo', '--stdout'], {
    encoding: 'utf8',
  });
  assert.equal(cli.status, 0, cli.stderr);
  assert.equal(cli.stdout, formatDesignSystem(system));
  assert.match(cli.stderr, /2 skipped\s*$/);
});
