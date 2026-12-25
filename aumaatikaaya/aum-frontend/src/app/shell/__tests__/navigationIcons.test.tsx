import { describe, expect, it } from 'vitest'
import { BadgeDollarSign, CaseSensitive, Dna, Mountain, MoundShovel, Sparkles, SquareSparkles } from 'lucide-react'

import { generateSidebarFromNavigation } from '@/platform/workspace/navigation-derived'
import { getNavIcon } from '../navigationIcons'

describe('navigationIcons', () => {
  it('resolves Genotyping CaseSensitive, distinct from Genomics Dna', () => {
    expect(getNavIcon('CaseSensitive')).toBe(CaseSensitive)
    expect(getNavIcon('Dna')).toBe(Dna)
    expect(getNavIcon('CaseSensitive')).not.toBe(getNavIcon('Dna'))
  })

  it('resolves Soil MoundShovel and AI SquareSparkles instead of the Sparkles fallback', () => {
    expect(getNavIcon('MoundShovel')).toBe(MoundShovel)
    expect(getNavIcon('SquareSparkles')).toBe(SquareSparkles)
    expect(getNavIcon('MoundShovel')).not.toBe(getNavIcon('Sparkles'))
    expect(getNavIcon('SquareSparkles')).not.toBe(getNavIcon('Sparkles'))
  })

  it('keeps Mountain and BadgeDollarSign resolvable (sections / planned Commercial)', () => {
    expect(getNavIcon('Mountain')).toBe(Mountain)
    expect(getNavIcon('BadgeDollarSign')).toBe(BadgeDollarSign)
    expect(getNavIcon('Sparkles')).toBe(Sparkles)
  })

  it('gives every live top-level division a unique icon in the collapsed rail', () => {
    const divisions = generateSidebarFromNavigation()
    const byIcon = new Map<unknown, string[]>()

    for (const division of divisions) {
      const Icon = getNavIcon(division.icon || '')
      byIcon.set(Icon, [...(byIcon.get(Icon) || []), division.label])
    }

    const duplicates = [...byIcon.entries()]
      .filter(([, labels]) => labels.length > 1)
      .map(([, labels]) => labels.join(' + '))

    expect(duplicates).toEqual([])
    expect(divisions.length).toBeGreaterThan(0)
  })
})
