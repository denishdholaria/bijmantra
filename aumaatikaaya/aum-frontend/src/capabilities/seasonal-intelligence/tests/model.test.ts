import { describe, expect, it } from 'vitest';
import {
  illustrativeLinks,
  illustrativeNodes,
  illustrativeSnapshots,
} from '../domain/model';

describe('Living Orrery illustrative model', () => {
  it('uses unique node identifiers and places nodes on the mechanism', () => {
    const ids = illustrativeNodes.map((node) => node.id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(illustrativeNodes.every((node) => Number.isFinite(node.angle))).toBe(true);
    expect(illustrativeNodes.every((node) => node.radius > 0)).toBe(true);
  });

  it('only links nodes that exist in the model', () => {
    const ids = new Set(illustrativeNodes.map((node) => node.id));
    expect(illustrativeLinks.length).toBeGreaterThan(0);
    for (const link of illustrativeLinks) {
      expect(ids.has(link.from), `missing source for ${link.id}`).toBe(true);
      expect(ids.has(link.to), `missing target for ${link.id}`).toBe(true);
      expect(link.explanation.length).toBeGreaterThan(20);
    }
  });

  it('labels every initial node and relationship as illustrative', () => {
    expect(illustrativeNodes.every((node) => node.status === 'illustrative')).toBe(true);
    expect(illustrativeLinks.every((link) => link.status === 'illustrative')).toBe(true);
  });

  it('presents season phases in increasing conceptual order', () => {
    expect(illustrativeSnapshots).toHaveLength(5);
    expect(illustrativeSnapshots.map((step) => step.dayOfSeason)).toEqual([1, 25, 70, 105, 140]);
  });
});
