#!/usr/bin/env node
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import path from 'node:path'

const REF = process.env.MODRINTH_CODE_REF || 'main'
const VENDOR_DIR = path.resolve('.vendor/modrinth-code')

await rm(VENDOR_DIR, { recursive: true, force: true })
await mkdir(path.dirname(VENDOR_DIR), { recursive: true })

execFileSync(
  'git',
  [
    'clone',
    '--depth=1',
    '--filter=blob:none',
    '--sparse',
    '--branch',
    REF,
    'https://github.com/modrinth/code.git',
    VENDOR_DIR,
  ],
  { stdio: 'inherit' },
)

execFileSync(
  'git',
  [
    '-C',
    VENDOR_DIR,
    'sparse-checkout',
    'set',
    '--no-cone',
    '/Cargo.toml',
    '/Cargo.lock',
    '/packages/modrinth-sandbox',
  ],
  { stdio: 'inherit' },
)

// Restrict workspace members to only packages/modrinth-sandbox so Cargo
// doesn't fail on missing sibling crates from the monorepo.
const cargoTomlPath = path.join(VENDOR_DIR, 'Cargo.toml')
const raw = await readFile(cargoTomlPath, 'utf8')
const patched = raw.replace(
  /members\s*=\s*\[[\s\S]*?\]/,
  'members = [\n  "packages/modrinth-sandbox",\n]',
)
if (patched === raw) {
  throw new Error('Failed to patch workspace members in .vendor/modrinth-code/Cargo.toml')
}
await writeFile(cargoTomlPath, patched, 'utf8')

console.log(`Prepared modrinth-sandbox (${REF}) at ${VENDOR_DIR}`)
