//! System tools — system info, memory usage, process list.

use serde_json::{Value, json};

use minds_tool_system::executor::{ExecutionContext, ToolError};
use minds_tool_system::manifest::{
    ExecutionPolicy, ExecutorRef, Platform, ToolAnnotations, ToolCategory, ToolManifest,
};
use minds_tool_system::result::ToolResult;

/// system_info tool manifest.
pub fn system_info_manifest() -> ToolManifest {
    ToolManifest {
        id: "system_info".into(),
        name: "system_info".into(),
        description: "Get basic system information: OS, architecture, computer name.".into(),
        version: "0.1.0".into(),
        category: ToolCategory::System,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {}
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "system_info".into(),
        },
        platform: vec![Platform::Windows, Platform::MacOS, Platform::Linux],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 5_000,
            ..Default::default()
        },
    }
}

/// memory_usage tool manifest.
pub fn memory_usage_manifest() -> ToolManifest {
    ToolManifest {
        id: "memory_usage".into(),
        name: "memory_usage".into(),
        description: "Get system memory usage: total, available, and used memory in bytes.".into(),
        version: "0.1.0".into(),
        category: ToolCategory::System,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {}
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "memory_usage".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 5_000,
            ..Default::default()
        },
    }
}

/// list_processes tool manifest.
pub fn list_processes_manifest() -> ToolManifest {
    ToolManifest {
        id: "list_processes".into(),
        name: "list_processes".into(),
        description: "List running processes with their PID, name, and memory usage.".into(),
        version: "0.1.0".into(),
        category: ToolCategory::System,
        pack_id: Some("desktop".into()),
        input_schema: json!({
            "type": "object",
            "properties": {
                "limit": {
                    "type": "integer",
                    "description": "Maximum number of processes to return (default: 100)"
                }
            }
        }),
        output_schema: None,
        executor: ExecutorRef::Native {
            function: "list_processes".into(),
        },
        platform: vec![Platform::Windows],
        dependencies: vec![],
        annotations: ToolAnnotations {
            read_only_hint: true,
            ..Default::default()
        },
        execution: ExecutionPolicy {
            timeout_ms: 10_000,
            ..Default::default()
        },
    }
}

/// system_info implementation (cross-platform).
pub fn system_info_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
    let output = json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "computer_name": hostname(),
    });
    Ok(ToolResult::json(output, 0))
}

fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown".to_string())
}

#[cfg(windows)]
mod win32 {
    use super::*;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub fn memory_usage_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        let mut status = MEMORYSTATUSEX::default();
        // Windows API requires the struct size to be set before the call.
        #[allow(clippy::field_reassign_with_default)]
        {
            status.dwLength = u32::try_from(std::mem::size_of::<MEMORYSTATUSEX>()).unwrap_or(0);
        }

        unsafe {
            GlobalMemoryStatusEx(&mut status)
                .map_err(|e| ToolError::Executor(format!("failed to get memory status: {e}")))?;
        }

        let output = json!({
            "total_bytes": status.ullTotalPhys,
            "available_bytes": status.ullAvailPhys,
            "used_bytes": status.ullTotalPhys - status.ullAvailPhys,
            "usage_percent": status.dwMemoryLoad
        });

        Ok(ToolResult::json(output, 0))
    }

    pub fn list_processes_fn(
        args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(100) as usize;

        let snapshot = unsafe {
            CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
                .map_err(|e| ToolError::Executor(format!("failed to create snapshot: {e}")))?
        };

        let mut entry = PROCESSENTRY32W::default();
        // Windows API requires the struct size to be set before the call.
        #[allow(clippy::field_reassign_with_default)]
        {
            entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(0);
        }

        let mut processes = Vec::new();

        unsafe {
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    if processes.len() >= limit {
                        break;
                    }

                    let name = String::from_utf16_lossy(
                        &entry
                            .szExeFile
                            .iter()
                            .take_while(|&&c| c != 0)
                            .copied()
                            .collect::<Vec<_>>(),
                    );

                    processes.push(json!({
                        "pid": entry.th32ProcessID,
                        "name": name
                    }));

                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
        }

        let _ = unsafe { windows::Win32::Foundation::CloseHandle(snapshot) };

        Ok(ToolResult::json(
            json!({
                "count": processes.len(),
                "processes": processes
            }),
            0,
        ))
    }
}

#[cfg(not(windows))]
mod win32 {
    use super::*;

    pub fn memory_usage_fn(_args: Value, _ctx: &ExecutionContext) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }

    pub fn list_processes_fn(
        _args: Value,
        _ctx: &ExecutionContext,
    ) -> Result<ToolResult, ToolError> {
        Ok(ToolResult::json(json!({"error": "Windows only"}), 0))
    }
}

pub use win32::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_info_manifest_is_valid() {
        let manifest = system_info_manifest();
        assert_eq!(manifest.id, "system_info");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn memory_usage_manifest_is_valid() {
        let manifest = memory_usage_manifest();
        assert_eq!(manifest.id, "memory_usage");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn list_processes_manifest_is_valid() {
        let manifest = list_processes_manifest();
        assert_eq!(manifest.id, "list_processes");
        assert!(manifest.annotations.read_only_hint);
    }

    #[test]
    fn system_info_returns_os_and_arch() {
        let ctx = ExecutionContext::new("test".to_string());
        let result = system_info_fn(json!({}), &ctx).unwrap();
        let content = &result.content;
        assert!(!content.is_empty());
    }
}
