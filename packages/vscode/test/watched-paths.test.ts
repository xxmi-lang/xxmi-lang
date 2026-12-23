import { describe, expect, it } from 'vitest';
import { isWorthReporting } from '../src/watched-paths.ts';

describe('isWorthReporting', () => {
  it.each(['Mods/a.ini', 'Mods/A.INI', 'xxmi.toml', '.hidden/a.ini'])(
    'reports the server file %s',
    (path) => {
      expect(isWorthReporting(path)).toBe(true);
    },
  );

  it.each(['SlotFix', 'Mods/Mod v1.2', 'Mods/Char.Skin', 'Mods/DISABLED Char'])(
    'reports the possible folder %s',
    (path) => {
      expect(isWorthReporting(path)).toBe(true);
    },
  );

  it.each(['Mods/Body.dds', 'Mods/Body.IB', 'Mods/Body-VB0.buf', 'ShaderFixes/a-ps.txt'])(
    'drops the obvious file %s',
    (path) => {
      expect(isWorthReporting(path)).toBe(false);
    },
  );

  it.each(['.git/objects/ab', 'node_modules/pkg', 'a/node_modules/pkg/lib'])(
    'drops %s, which the server never enters',
    (path) => {
      expect(isWorthReporting(path)).toBe(false);
    },
  );
});
