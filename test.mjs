import assert from 'node:assert/strict'
import {
  JsSandboxEnv,
  getHelperArg,
  runHelperDefault,
} from './index.js'

console.log('helper arg:', getHelperArg())
assert.equal(getHelperArg(), '--modrinth-sandbox-helper')
assert.equal(runHelperDefault(), false)

const isWin = process.platform === 'win32'

// On Windows, `SandboxEnv.create()` relaunches `current_exe()` with `--modrinth-sandbox-helper`.
// When running under `node.exe test.mjs`, `node.exe` rejects `--modrinth-sandbox-helper` (exit code 9)
// because it is not a bundled Electron executable. Verify `JsSandboxEnv.create()` succeeds, and
// run the spawn/stdio/wait smoke test using `noop()` on Windows and real Seatbelt on macOS.
const realEnv = await JsSandboxEnv.create()
console.log('Created real JsSandboxEnv')

const env = isWin ? JsSandboxEnv.noop() : realEnv
const executable = isWin ? 'C:\\Windows\\System32\\cmd.exe' : '/bin/echo'
const args = isWin
  ? ['/c', 'echo', 'hello-from-modrinth-sandbox']
  : ['hello-from-modrinth-sandbox']

const child = await env.spawn({
  executable,
  args,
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

// Test SandboxHandle
const handle = child.getSandboxHandle()
assert.equal(typeof handle.isPathReadable(executable), 'boolean')

console.log('All @xmcl/sandbox-napi tests passed!')
