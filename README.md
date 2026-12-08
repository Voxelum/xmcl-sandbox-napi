# @xmcl/sandbox-napi

N-API wrapper around [`modrinth-sandbox`](https://github.com/modrinth/code/tree/main/packages/modrinth-sandbox) so Electron / Node.js can launch sandboxed Minecraft instances (and arbitrary sandboxed processes) using OS primitives:

- **Windows**: AppContainer
- **macOS**: Seatbelt
- **Linux**: Bubblewrap / Flatpak portal

## Build

Requires Rust (edition 2024) and JDK 21+ (used by `modrinth-sandbox/build.rs` via Gradle to compile `SandboxAgent.jar`).

```bash
pnpm --filter @xmcl/sandbox-napi run build
```

## Electron Usage

Call `runHelperDefault()` at the very start of Electron main startup (before creating windows or initializing services), and exit immediately if it returns `true`:

```ts
import { JsSandboxEnv, runHelperDefault } from '@xmcl/sandbox-napi'

if (runHelperDefault()) {
  process.exit(0)
}

const env = await JsSandboxEnv.create()
const child = await env.spawnMinecraft({
  jrePath: '/path/to/jre',
  classpath: ['/path/to/minecraft.jar'],
  nativesPath: '/path/to/natives',
  assetsPath: '/path/to/assets',
  instancePath: '/path/to/instance',
  mainClass: 'net.minecraft.client.main.Main',
  mainClassArgs: ['--version', '1.21.4'],
  stdout: 'Pipe',
  stderr: 'Pipe',
})

const status = await child.wait()
```
