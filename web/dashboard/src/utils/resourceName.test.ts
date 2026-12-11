import { describe, expect, it } from 'vitest';
import { isValidResourceName, resourceNameProblem } from './resourceName';

const VALID = ['abc', 'acme', 'acme-store', 'web-shop-2', 'a1b', 'a--b', 'a'.repeat(30)];

describe('isValidResourceName', () => {
  it('accepts names that follow the id rule', () => {
    for (const name of VALID) {
      expect(isValidResourceName(name), name).toBe(true);
    }
  });

  it('rejects names that break it', () => {
    for (const name of ['', 'ab', 'a'.repeat(31), 'Acme', 'acme store', 'acme_store', '1acme', '-acme', 'acme-']) {
      expect(isValidResourceName(name), name).toBe(false);
    }
  });
});

describe('resourceNameProblem', () => {
  it('has nothing to say about valid names', () => {
    for (const name of VALID) {
      expect(resourceNameProblem(name), name).toBeNull();
    }
  });

  it('names the first problem the user can fix', () => {
    expect(resourceNameProblem('')).toBe('Enter a name.');
    expect(resourceNameProblem('Acme Store')).toBe('Use lowercase letters only.');
    expect(resourceNameProblem('acme store')).toBe('Use hyphens instead of spaces.');
    expect(resourceNameProblem('acme_store')).toBe('Use only lowercase letters, digits and hyphens.');
    expect(resourceNameProblem('42-labs')).toBe('Start with a letter.');
    expect(resourceNameProblem('-acme')).toBe('Start with a letter.');
    expect(resourceNameProblem('ab')).toBe('Use at least 3 characters.');
    expect(resourceNameProblem('a'.repeat(31))).toBe('Use at most 30 characters.');
    expect(resourceNameProblem('acme-')).toBe('End with a letter or digit.');
  });
});
