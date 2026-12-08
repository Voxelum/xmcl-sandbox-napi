use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    io::{Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex as StdMutex},
};

use modrinth_sandbox::{
    ExposedPath, PathPermission, PathRule, SandboxArg, SandboxChild, SandboxCommand, SandboxEnv,
    SandboxExitStatus, SandboxHandle, SandboxStdio,
    minecraft::{MinecraftCommand, MinecraftLoggingConfig, setup_minecraft_command},
};
use napi::bindgen_prelude::*;
use napi_derive::napi;
use tokio::sync::Mutex as TokioMutex;

static HELPER_COMMAND: StdMutex<Option<(PathBuf, Vec<OsString>)>> = StdMutex::new(None);

fn make_configured_helper() -> std::process::Command {
    if let Ok(guard) = HELPER_COMMAND.lock() {
        if let Some((exe, args)) = guard.as_ref() {
            let mut cmd = std::process::Command::new(exe);
            cmd.args(args);
            return cmd;
        }
    }
    modrinth_sandbox::helper::make_default()
}

fn to_napi_err(err: impl std::fmt::Display) -> Error {
    Error::from_reason(err.to_string())
}

/// Standard I/O configuration for a sandboxed child process.
#[napi(string_enum)]
#[derive(Debug, PartialEq, Eq)]
pub enum JsSandboxStdio {
    Null,
    Inherit,
    Pipe,
}

impl From<JsSandboxStdio> for SandboxStdio {
    fn from(value: JsSandboxStdio) -> Self {
        match value {
            JsSandboxStdio::Null => SandboxStdio::Null,
            JsSandboxStdio::Inherit => SandboxStdio::Inherit,
            JsSandboxStdio::Pipe => SandboxStdio::Pipe,
        }
    }
}

/// Permission level when exposing a host path to a running sandbox.
#[napi(string_enum)]
#[derive(Debug, PartialEq, Eq)]
pub enum JsPathPermission {
    ReadOnly,
    ReadWrite,
}

impl From<JsPathPermission> for PathPermission {
    fn from(value: JsPathPermission) -> Self {
        match value {
            JsPathPermission::ReadOnly => PathPermission::ReadOnly,
            JsPathPermission::ReadWrite => PathPermission::ReadWrite,
        }
    }
}

/// Rule kind for controlling which host paths can be exposed to the sandbox.
#[napi(string_enum)]
#[derive(Debug, PartialEq, Eq)]
pub enum JsPathRuleKind {
    HardBlock,
    HardBlockWrite,
    SoftBlock,
    SoftBlockWrite,
    Unblock,
    UnblockRead,
}

/// A path rule controlling sandbox access to a host path.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct JsPathRule {
    pub kind: JsPathRuleKind,
    pub path: String,
}

impl From<JsPathRule> for PathRule {
    fn from(value: JsPathRule) -> Self {
        let p = PathBuf::from(value.path);
        match value.kind {
            JsPathRuleKind::HardBlock => PathRule::HardBlock(p),
            JsPathRuleKind::HardBlockWrite => PathRule::HardBlockWrite(p),
            JsPathRuleKind::SoftBlock => PathRule::SoftBlock(p),
            JsPathRuleKind::SoftBlockWrite => PathRule::SoftBlockWrite(p),
            JsPathRuleKind::Unblock => PathRule::Unblock(p),
            JsPathRuleKind::UnblockRead => PathRule::UnblockRead(p),
        }
    }
}

/// Result of exposing a path to a running sandbox via `SandboxHandle.exposePath`.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct JsExposedPath {
    /// `"direct"` if the path is accessible at the same path inside the sandbox,
    /// or `"proxied"` if it is accessible at `proxiedPath`.
    pub kind: String,
    pub proxied_path: Option<String>,
}

impl From<ExposedPath> for JsExposedPath {
    fn from(value: ExposedPath) -> Self {
        match value {
            ExposedPath::Direct => Self {
                kind: "direct".to_string(),
                proxied_path: None,
            },
            ExposedPath::Proxied(p) => Self {
                kind: "proxied".to_string(),
                proxied_path: Some(p.to_string_lossy().into_owned()),
            },
        }
    }
}

/// Exit status of a sandboxed child process.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct JsSandboxExitStatus {
    pub success: bool,
    pub code: Option<i32>,
    pub description: String,
}

impl From<SandboxExitStatus> for JsSandboxExitStatus {
    fn from(value: SandboxExitStatus) -> Self {
        Self {
            success: value.success(),
            code: value.code(),
            description: value.to_string(),
        }
    }
}

/// Low-level configuration for spawning an arbitrary process inside a sandbox.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct JsSandboxCommand {
    pub executable: String,
    pub args: Option<Vec<String>>,
    pub ensure_dirs_exist: Option<Vec<String>>,
    pub read_only_paths: Option<Vec<String>>,
    pub read_write_paths: Option<Vec<String>>,
    pub path_rules: Option<Vec<JsPathRule>>,
    pub registry_read_keys: Option<Vec<String>>,
    pub working_directory: Option<String>,
    pub passthrough_environment: Option<Vec<String>>,
    pub extra_environment: Option<std::collections::HashMap<String, String>>,
    pub allow_network: Option<bool>,
    pub is_jvm: Option<bool>,
    pub die_with_parent: Option<bool>,
    pub stdin: Option<JsSandboxStdio>,
    pub stdout: Option<JsSandboxStdio>,
    pub stderr: Option<JsSandboxStdio>,
    pub app_container_name: Option<String>,
    pub app_container_description: Option<String>,
}

impl From<JsSandboxCommand> for SandboxCommand {
    fn from(js: JsSandboxCommand) -> Self {
        let mut cmd = SandboxCommand::default();
        cmd.executable = PathBuf::from(js.executable);
        if let Some(args) = js.args {
            cmd.args = args.into_iter().map(SandboxArg::from).collect();
        }
        if let Some(dirs) = js.ensure_dirs_exist {
            cmd.ensure_dirs_exist = dirs.into_iter().map(PathBuf::from).collect();
        }
        if let Some(ro) = js.read_only_paths {
            cmd.read_only_paths = ro.into_iter().map(PathBuf::from).collect();
        }
        if let Some(rw) = js.read_write_paths {
            cmd.read_write_paths = rw.into_iter().map(PathBuf::from).collect();
        }
        if let Some(rules) = js.path_rules {
            cmd.path_rules = rules.into_iter().map(PathRule::from).collect();
        }
        if let Some(keys) = js.registry_read_keys {
            cmd.registry_read_keys = keys;
        }
        if let Some(wd) = js.working_directory {
            cmd.working_directory = Some(PathBuf::from(wd));
        }
        if let Some(env_keys) = js.passthrough_environment {
            cmd.passthrough_environment = env_keys
                .into_iter()
                .map(SandboxArg::from)
                .collect::<BTreeSet<_>>();
        }
        if let Some(extra_env) = js.extra_environment {
            cmd.extra_environment = extra_env
                .into_iter()
                .map(|(k, v)| (SandboxArg::from(k), SandboxArg::from(v)))
                .collect::<BTreeMap<_, _>>();
        }
        if let Some(allow_network) = js.allow_network {
            cmd.allow_network = allow_network;
        }
        if let Some(is_jvm) = js.is_jvm {
            cmd.is_jvm = is_jvm;
        }
        if let Some(die_with_parent) = js.die_with_parent {
            cmd.die_with_parent = die_with_parent;
        }
        if let Some(stdin) = js.stdin {
            cmd.stdin = stdin.into();
        }
        if let Some(stdout) = js.stdout {
            cmd.stdout = stdout.into();
        }
        if let Some(stderr) = js.stderr {
            cmd.stderr = stderr.into();
        }
        if let Some(name) = js.app_container_name {
            cmd.app_container_name = SandboxArg::from(name);
        }
        if let Some(desc) = js.app_container_description {
            cmd.app_container_description = SandboxArg::from(desc);
        }
        cmd
    }
}

/// Optional version-specific logging configuration for Minecraft.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct JsMinecraftLoggingConfig {
    pub path: String,
    pub argument: String,
}

impl From<JsMinecraftLoggingConfig> for MinecraftLoggingConfig {
    fn from(value: JsMinecraftLoggingConfig) -> Self {
        Self {
            path: PathBuf::from(value.path),
            argument: value.argument,
        }
    }
}

/// High-level configuration for spawning a Minecraft instance in a sandbox.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct JsMinecraftCommand {
    pub jre_path: String,
    pub java_agent: Option<String>,
    pub classpath: Vec<String>,
    pub natives_path: String,
    pub assets_path: String,
    pub logging_config: Option<JsMinecraftLoggingConfig>,
    pub instance_path: String,
    pub persistent_dir: Option<String>,
    pub launcher_files_dir: Option<String>,
    pub read_only_paths: Option<Vec<String>>,
    pub read_write_paths: Option<Vec<String>>,
    pub path_rules: Option<Vec<JsPathRule>>,
    pub allow_network: Option<bool>,
    pub jvm_args: Option<Vec<String>>,
    pub main_class: String,
    pub main_class_args: Option<Vec<String>>,
    pub extra_environment: Option<std::collections::HashMap<String, String>>,
    pub stdin: Option<JsSandboxStdio>,
    pub stdout: Option<JsSandboxStdio>,
    pub stderr: Option<JsSandboxStdio>,
}

impl From<JsMinecraftCommand> for MinecraftCommand {
    fn from(js: JsMinecraftCommand) -> Self {
        let mut cmd = MinecraftCommand::default();
        cmd.jre_path = PathBuf::from(js.jre_path);
        cmd.java_agent = js.java_agent.map(PathBuf::from);
        cmd.classpath = js.classpath.into_iter().map(PathBuf::from).collect();
        cmd.natives_path = PathBuf::from(js.natives_path);
        cmd.assets_path = PathBuf::from(js.assets_path);
        cmd.logging_config = js.logging_config.map(MinecraftLoggingConfig::from);
        cmd.instance_path = PathBuf::from(js.instance_path);
        cmd.persistent_dir = js.persistent_dir.map(PathBuf::from);
        cmd.launcher_files_dir = js.launcher_files_dir.map(PathBuf::from);
        if let Some(ro) = js.read_only_paths {
            cmd.read_only_paths = ro.into_iter().map(PathBuf::from).collect();
        }
        if let Some(rw) = js.read_write_paths {
            cmd.read_write_paths = rw.into_iter().map(PathBuf::from).collect();
        }
        if let Some(rules) = js.path_rules {
            cmd.path_rules = rules.into_iter().map(PathRule::from).collect();
        }
        if let Some(allow_network) = js.allow_network {
            cmd.allow_network = allow_network;
        }
        if let Some(jvm_args) = js.jvm_args {
            cmd.jvm_args = jvm_args.into_iter().map(SandboxArg::from).collect();
        }
        cmd.main_class = SandboxArg::from(js.main_class);
        if let Some(main_args) = js.main_class_args {
            cmd.main_class_args = main_args.into_iter().map(SandboxArg::from).collect();
        }
        if let Some(extra_env) = js.extra_environment {
            cmd.extra_environment = extra_env
                .into_iter()
                .map(|(k, v)| (SandboxArg::from(k), SandboxArg::from(v)))
                .collect::<BTreeMap<_, _>>();
        }
        if let Some(stdin) = js.stdin {
            cmd.stdin = stdin.into();
        }
        if let Some(stdout) = js.stdout {
            cmd.stdout = stdout.into();
        }
        if let Some(stderr) = js.stderr {
            cmd.stderr = stderr.into();
        }
        cmd
    }
}

/// The default helper argument passed when relaunching the executable as a sandbox helper.
#[napi]
pub fn get_helper_arg() -> String {
    modrinth_sandbox::helper::HELPER_ARG.to_string()
}

/// Handles a sandbox helper invocation for the default helper command.
/// Call this near the start of Electron main startup before initializing the app.
/// Returns `true` if this process was launched as a helper and handled it (caller should exit).
#[napi]
pub fn run_helper_default() -> Result<bool> {
    modrinth_sandbox::helper::run_default().map_err(to_napi_err)
}

/// Handles a sandbox helper invocation using explicit arguments (excluding `--modrinth-sandbox-helper`).
#[napi]
pub fn run_helper_with_args(args: Vec<String>) -> Result<bool> {
    let os_args: Vec<OsString> = args.into_iter().map(OsString::from).collect();
    modrinth_sandbox::helper::run_with_args(os_args).map_err(to_napi_err)
}

/// Handle for managing which files a running `SandboxChild` can access.
#[napi]
pub struct JsSandboxHandle {
    inner: SandboxHandle,
}

#[napi]
impl JsSandboxHandle {
    #[napi]
    pub fn expose_path(&self, path: String, permission: JsPathPermission) -> Result<JsExposedPath> {
        let exposed = self
            .inner
            .expose_path(std::path::Path::new(&path), permission.into())
            .map_err(to_napi_err)?;
        Ok(exposed.into())
    }

    #[napi]
    pub fn is_path_readable(&self, path: String) -> bool {
        self.inner.is_path_readable(std::path::Path::new(&path))
    }

    #[napi]
    pub fn is_path_writable(&self, path: String) -> bool {
        self.inner.is_path_writable(std::path::Path::new(&path))
    }

    #[napi]
    pub fn is_path_risky_or_blocked(&self, path: String) -> bool {
        self.inner
            .is_path_risky_or_blocked(std::path::Path::new(&path))
    }
}

/// Handle to a running sandboxed child process.
#[napi]
pub struct JsSandboxChild {
    pid: Option<u32>,
    handle: SandboxHandle,
    child: Arc<TokioMutex<SandboxChild>>,
    kill_notify: Arc<tokio::sync::Notify>,
    stdin: Arc<StdMutex<Option<std::io::PipeWriter>>>,
    stdout: Arc<StdMutex<Option<std::io::PipeReader>>>,
    stderr: Arc<StdMutex<Option<std::io::PipeReader>>>,
}

impl JsSandboxChild {
    fn from_child(mut child: SandboxChild) -> Self {
        let pid = child.id();
        let handle = child.get_sandbox_handle();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        Self {
            pid,
            handle,
            child: Arc::new(TokioMutex::new(child)),
            kill_notify: Arc::new(tokio::sync::Notify::new()),
            stdin: Arc::new(StdMutex::new(stdin)),
            stdout: Arc::new(StdMutex::new(stdout)),
            stderr: Arc::new(StdMutex::new(stderr)),
        }
    }
}

#[napi]
impl JsSandboxChild {
    /// OS process ID of the child process, if available.
    #[napi(getter)]
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// Returns a handle for managing dynamic file access of this sandboxed process.
    #[napi]
    pub fn get_sandbox_handle(&self) -> JsSandboxHandle {
        JsSandboxHandle {
            inner: self.handle.clone(),
        }
    }

    /// Attempts to collect the exit status of the child without blocking.
    #[napi]
    pub async fn try_wait(&self) -> Result<Option<JsSandboxExitStatus>> {
        let mut guard = self.child.lock().await;
        let status = guard.try_wait().map_err(to_napi_err)?;
        Ok(status.map(JsSandboxExitStatus::from))
    }

    /// Waits for the child process to exit and returns its exit status.
    #[napi]
    pub async fn wait(&self) -> Result<JsSandboxExitStatus> {
        let kill_rx = self.kill_notify.notified();
        tokio::pin!(kill_rx);
        let mut guard = self.child.lock().await;
        if let Some(status) = guard.try_wait().map_err(to_napi_err)? {
            return Ok(status.into());
        }
        tokio::select! {
            res = guard.wait() => {
                let status = res.map_err(to_napi_err)?;
                Ok(status.into())
            }
            _ = &mut kill_rx => {
                guard.kill().await.map_err(to_napi_err)?;
                let status = guard.wait().await.map_err(to_napi_err)?;
                Ok(status.into())
            }
        }
    }

    /// Forces the child process to exit (even if `wait()` is currently in flight).
    #[napi]
    pub async fn kill(&self) -> Result<()> {
        if let Ok(mut guard) = self.child.try_lock() {
            guard.kill().await.map_err(to_napi_err)
        } else {
            self.kill_notify.notify_one();
            Ok(())
        }
    }

    /// Writes bytes to the child's stdin pipe (requires `stdin: "Pipe"`).
    #[napi]
    pub async fn write_stdin(&self, data: Buffer) -> Result<u32> {
        let stdin = Arc::clone(&self.stdin);
        let bytes = data.to_vec();
        tokio::task::spawn_blocking(move || {
            let mut guard = stdin
                .lock()
                .map_err(|_| Error::from_reason("stdin mutex poisoned"))?;
            let writer = guard
                .as_mut()
                .ok_or_else(|| Error::from_reason("stdin is not piped or already closed"))?;
            let n = writer.write(&bytes).map_err(to_napi_err)?;
            writer.flush().map_err(to_napi_err)?;
            Ok(n as u32)
        })
        .await
        .map_err(to_napi_err)?
    }

    /// Closes the child's stdin pipe.
    #[napi]
    pub fn close_stdin(&self) -> Result<()> {
        let mut guard = self
            .stdin
            .lock()
            .map_err(|_| Error::from_reason("stdin mutex poisoned"))?;
        guard.take();
        Ok(())
    }

    /// Reads a chunk from the child's stdout pipe (requires `stdout: "Pipe"`).
    /// Returns `null` on EOF.
    #[napi]
    pub async fn read_stdout(&self, max_bytes: Option<u32>) -> Result<Option<Buffer>> {
        let stdout = Arc::clone(&self.stdout);
        let cap = max_bytes.unwrap_or(65536) as usize;
        tokio::task::spawn_blocking(move || {
            let mut guard = stdout
                .lock()
                .map_err(|_| Error::from_reason("stdout mutex poisoned"))?;
            let reader = match guard.as_mut() {
                Some(r) => r,
                None => return Ok(None),
            };
            let mut buf = vec![0u8; cap];
            let n = reader.read(&mut buf).map_err(to_napi_err)?;
            if n == 0 {
                Ok(None)
            } else {
                buf.truncate(n);
                Ok(Some(Buffer::from(buf)))
            }
        })
        .await
        .map_err(to_napi_err)?
    }

    /// Reads a chunk from the child's stderr pipe (requires `stderr: "Pipe"`).
    /// Returns `null` on EOF.
    #[napi]
    pub async fn read_stderr(&self, max_bytes: Option<u32>) -> Result<Option<Buffer>> {
        let stderr = Arc::clone(&self.stderr);
        let cap = max_bytes.unwrap_or(65536) as usize;
        tokio::task::spawn_blocking(move || {
            let mut guard = stderr
                .lock()
                .map_err(|_| Error::from_reason("stderr mutex poisoned"))?;
            let reader = match guard.as_mut() {
                Some(r) => r,
                None => return Ok(None),
            };
            let mut buf = vec![0u8; cap];
            let n = reader.read(&mut buf).map_err(to_napi_err)?;
            if n == 0 {
                Ok(None)
            } else {
                buf.truncate(n);
                Ok(Some(Buffer::from(buf)))
            }
        })
        .await
        .map_err(to_napi_err)?
    }
}

/// Sandbox environment for spawning isolated processes.
#[napi]
pub struct JsSandboxEnv {
    inner: SandboxEnv,
}

#[napi]
impl JsSandboxEnv {
    /// Creates a real OS-backed sandbox environment (AppContainer / Seatbelt / Bubblewrap / Flatpak).
    #[napi(factory)]
    pub async fn create() -> Result<Self> {
        let inner = SandboxEnv::with_helper(make_configured_helper)
            .await
            .map_err(to_napi_err)?;
        Ok(Self { inner })
    }

    /// Creates a real OS-backed sandbox environment with a custom helper executable and prefix arguments.
    /// Useful in Electron dev mode or Node.js where `current_exe()` (`electron.exe` / `node.exe`)
    /// requires a script path argument before `--modrinth-sandbox-helper`.
    #[napi(factory)]
    pub async fn create_with_helper(executable: String, args: Vec<String>) -> Result<Self> {
        {
            let mut guard = HELPER_COMMAND
                .lock()
                .map_err(|_| Error::from_reason("helper command mutex poisoned"))?;
            *guard = Some((
                PathBuf::from(executable),
                args.into_iter().map(OsString::from).collect(),
            ));
        }
        let inner = SandboxEnv::with_helper(make_configured_helper)
            .await
            .map_err(to_napi_err)?;
        Ok(Self { inner })
    }

    /// Creates a no-op sandbox environment (runs processes without OS sandboxing).
    #[napi(factory)]
    pub fn noop() -> Self {
        Self {
            inner: SandboxEnv::noop(),
        }
    }

    /// Spawns a low-level `SandboxCommand` inside the sandbox.
    #[napi]
    pub async fn spawn(&self, command: JsSandboxCommand) -> Result<JsSandboxChild> {
        let child = self.inner.spawn(command.into()).await.map_err(to_napi_err)?;
        Ok(JsSandboxChild::from_child(child))
    }

    /// Sets up and spawns a `MinecraftCommand` inside the sandbox.
    #[napi]
    pub async fn spawn_minecraft(&self, command: JsMinecraftCommand) -> Result<JsSandboxChild> {
        let sandbox_cmd = setup_minecraft_command(command.into())
            .await
            .map_err(to_napi_err)?;
        let child = self.inner.spawn(sandbox_cmd).await.map_err(to_napi_err)?;
        Ok(JsSandboxChild::from_child(child))
    }
}
