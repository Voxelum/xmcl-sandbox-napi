import assert from 'node:assert/strict'
import {
  JsSandboxEnv,
  getHelperArg,
  runHelperDefault,
} from './index.js'

console.log('helper arg:', getHelperArg())
assert.equal(getHelperArg(), '--modrinth-sandbox-helper')
assert.equal(runHelperDefault(), false)

// 1. Test real OS sandbox env (macOS Seatbelt / Linux bwrap / Windows AppContainer)
const env = await JsSandboxEnv.create()
console.log('Created real JsSandboxEnv')

const child = await env.spawn({
  executable: '/bin/echo',
  args: ['hello-from-modrinth-sandbox'],
  stdout: 'Pipe',
  stderr: 'Pipe',
  stdin: 'Null',
})

console.log('Spawned child pid:', child.pid)

const chunks = []
while (true) {
  const buf = await child.readStdout()
  if (buf === null) break
  chunks.push(buf)
}
const output = Buffer.concat(chunks).toString('utf8').trim()
console.log('stdout:', output)
assert.equal(output, 'hello-from-modrinth-sandbox')

const status = await child.wait()
console.log('exit status:', status)
assert.equal(status.success, true)
assert.equal(status.code, 0)

// 2. Test SandboxHandle
const handle = child.getSandboxHandle()
assert.equal(typeof handle.isPathReadable('/bin/echo'), 'boolean')

console.log('All @xmcl/sandbox-napi tests passed!')
