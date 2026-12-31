// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) type Outcome = Result<String, (String, String)>;

pub(super) fn required(language: &str, profile: Option<&str>) -> &'static [&'static str] {
    match language {
        "python" => {
            if cfg!(windows) {
                &["python"]
            } else {
                &["python3"]
            }
        }
        "go" => &["go"],
        "gdscript" => &["godot"],
        "lua_table" => &["lua"],
        "typescript" => &["node", "tsc"],
        "csharp" if profile == Some("godot") => &["Godot"],
        "csharp" if profile == Some("unity") => &["Unity"],
        "csharp" => &["dotnet"],
        "java" => &["java", "javac"],
        "rust" => &["rustc", "cargo"],
        "cpp" => &["C++", "cmake"],
        "angelscript_unreal" if profile == Some("sdk") => &["asrun"],
        "angelscript_unreal" => &["Unreal AngelScript"],
        "cpp_unreal" => &["C++", "Unreal"],
        _ => &[],
    }
}

fn hint(tool: &str) -> String {
    let package = match tool {
        "tsc" => "TypeScript (npm install -g typescript)",
        "node" => "Node.js",
        "dotnet" => ".NET SDK 8+ and Microsoft.NETCore.App 8 (check global.json)",
        "java" | "javac" => "JDK",
        "cargo" | "rustc" => "Rust via rustup",
        "C++" => "C++17 compiler",
        _ => tool,
    };
    let platform = match env::consts::OS {
        "windows" => "Check PATH with Get-Command in PowerShell and reopen the terminal.",
        "macos" => "Check PATH with command -v and your Homebrew bin directory.",
        "linux" => "Check PATH with command -v and your distribution package manager.",
        _ => "Check PATH.",
    };
    let example = match (env::consts::OS, tool) {
        ("macos", "lua")
            if ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
                .iter()
                .any(|p| Path::new(p).is_file()) =>
        {
            " Try brew install lua."
        }
        ("linux", "lua")
            if Path::new("/etc/debian_version").exists() && Path::new("/usr/bin/apt").exists() =>
        {
            " Try sudo apt install lua5.4."
        }
        ("windows", "lua") => " Add the directory containing lua.exe to PATH.",
        _ => "",
    };
    format!(
        "Check {package} for {}. {platform}{example}",
        env::consts::ARCH
    )
}

fn paths(name: &str) -> Vec<PathBuf> {
    let suffixes: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .flat_map(|dir| {
            suffixes
                .iter()
                .map(move |suffix| dir.join(format!("{name}{suffix}")))
        })
        .filter(|p| p.is_file())
        .collect()
}

fn run(path: &Path, args: &[&str], root: &Path) -> Result<String, String> {
    // An anonymous file avoids filling a pipe while polling a verbose compiler.
    use std::io::{Read, Seek};
    let mut capture = tempfile::tempfile().map_err(|e| e.to_string())?;
    let redirect = || capture.try_clone().map_err(|e| e.to_string());
    let mut child = Command::new(path)
        .args(args)
        .current_dir(root)
        .env("GOTOOLCHAIN", "local")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("DOTNET_NOLOGO", "1")
        .stdin(Stdio::null())
        .stdout(redirect()?)
        .stderr(redirect()?)
        .spawn()
        .map_err(|e| e.to_string())?;
    let start = Instant::now();
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if start.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("version check timed out".into());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    capture.rewind().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    capture
        .take(65536)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim();
    if status.success() && !text.is_empty() {
        Ok(text.into())
    } else {
        Err(format!(
            "{}: {}",
            status,
            text.lines().next().unwrap_or("no version output")
        ))
    }
}

fn check(path: &Path, tool: &str, root: &Path) -> Result<String, String> {
    let flag = match tool {
        "go" => "version",
        "lua" => "-v",
        "java" | "javac" => "-version",
        _ => "--version",
    };
    let args = if path.file_stem().is_some_and(|s| s == "cl") {
        vec!["/?"]
    } else {
        vec![flag]
    };
    let output = run(path, &args, root)?;
    let version = output.lines().next().unwrap_or_default();
    if matches!(tool, "python" | "python3")
        && !version
            .strip_prefix("Python 3.")
            .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
            .is_some_and(|v| v >= 9)
    {
        return Err(format!("expected Python 3.9+, got {version}"));
    }
    if tool == "go"
        && !version
            .split_whitespace()
            .nth(2)
            .and_then(|v| v.strip_prefix("go1."))
            .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
            .is_some_and(|n| n >= 26)
    {
        return Err(format!("expected Go 1.26+, got {version}"));
    }
    if tool == "godot"
        && !matches!(
            version.split('.').take(2).collect::<Vec<_>>().as_slice(),
            ["4", "7" | "8"]
        )
    {
        return Err(format!("expected Godot 4.7 or 4.8, got {version}"));
    }
    if tool == "dotnet" {
        let major = version
            .split('.')
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        if major < 8 {
            return Err(format!("selected SDK {version}, need SDK >= 8"));
        }
        let runtimes = run(path, &["--list-runtimes"], root)?;
        if !runtimes
            .lines()
            .any(|l| l.starts_with("Microsoft.NETCore.App 8."))
        {
            return Err(format!("SDK {version}, missing Microsoft.NETCore.App 8"));
        }
    }
    Ok(version.into())
}

pub(super) fn probe(tool: &str, root: &Path) -> Outcome {
    let names: &[&str] = match tool {
        "Unity" | "Unreal" | "Unreal AngelScript" | "Godot" => {
            return Err((
                "engine environment unverified".into(),
                format!(
                    "Verify {tool} in the engine project, or use --scope export for generation only."
                ),
            ));
        }
        "lua" => &["lua5.4", "lua5.3", "lua", "lua5.5", "luajit"],
        "C++" => &["c++", "clang++", "g++", "clang-cl", "cl"],
        _ => &[tool],
    };
    let mut failures = Vec::new();
    for name in names {
        if let Some(path) = paths(name).first() {
            // asrun treats even --version as a script path.
            if tool == "asrun" {
                return Ok(format!("{} (path only)", path.display()));
            }
            match check(path, tool, root) {
                Ok(version) => return Ok(format!("{} ({})", version, path.display())),
                Err(e) => failures.push(format!("{}: {e}", path.display())),
            }
        }
    }
    if failures.is_empty() {
        failures.push(format!("{} not found on PATH", names.join(" or ")))
    }
    Err((failures.join(", "), hint(tool)))
}
