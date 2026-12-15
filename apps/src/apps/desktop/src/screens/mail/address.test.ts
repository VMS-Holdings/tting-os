import { describe, expect, it } from 'vitest'
import { addressLine, splitAddresses } from './address'

describe('mail addresses', () => {
  it('splits a typed line and keeps quoted names', () => {
    expect(splitAddresses('a@x.com; Kim <k@x.com>,\n"Lee, J" <j@x.com>, ')).toEqual(['a@x.com', 'Kim <k@x.com>', '"Lee, J" <j@x.com>'])
    expect(splitAddresses('  ')).toEqual([])
  })
  it('round-trips names with commas', () => {
    const list = [
      { email: 'j@x.com', name: 'Lee, J' },
      { email: 'a@x.com', name: null },
    ]
    expect(splitAddresses(addressLine(list))).toEqual(['"Lee, J" <j@x.com>', 'a@x.com'])
  })
})
