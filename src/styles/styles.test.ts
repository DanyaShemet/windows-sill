import { expect, test } from 'vitest'

const sheets = import.meta.glob<string>('../**/*.css', { query: '?raw', import: 'default', eager: true })

// Стилі всіх вікон завантажуються разом, тож однакова назва у двох файлах ламає обидва.
test('a class belongs to one stylesheet', () => {
  const owners = new Map<string, Set<string>>()
  for (const [file, css] of Object.entries(sheets)) {
    for (const [name] of css.matchAll(/^\.[a-z][\w-]*/gm)) owners.set(name, (owners.get(name) ?? new Set()).add(file))
  }
  expect(owners.size).toBeGreaterThan(100)
  expect([...owners].filter(([, files]) => files.size > 1).map(([name]) => name)).toEqual([])
})
