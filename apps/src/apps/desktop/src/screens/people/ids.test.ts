import { describe, expect, it } from 'vitest'
import { PERSON_ID_FIELDS } from '../../api-types'
import { ID_HINTS, ID_LABELS, idChanged, idValue } from './ids'

describe('person ids', () => {
  it('trims only, and empty clears the field', () => {
    expect(idValue('  338d872b-594c ')).toBe('338d872b-594c')
    expect(idValue('   ')).toBeNull()
    expect(idValue('')).toBeNull()
    expect(idValue('A@B.c')).toBe('A@B.c')
  })

  it('saves only when the trimmed value differs', () => {
    expect(idChanged('kim-gh', ' kim-gh ')).toBe(false)
    expect(idChanged(null, '  ')).toBe(false)
    expect(idChanged(undefined, '')).toBe(false)
    expect(idChanged('kim-gh', '')).toBe(true)
    expect(idChanged(null, 'U012AB')).toBe(true)
  })

  it('has a label and a hint for every field', () => {
    for (const f of PERSON_ID_FIELDS) {
      expect(ID_LABELS[f]).toBeTruthy()
      expect(ID_HINTS[f]).toBeTruthy()
    }
  })
})
