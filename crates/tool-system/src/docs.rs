//! Tool documentation generator — produce markdown from ToolManifest.
//!
//! This module generates human-readable documentation from tool manifests,
//! including parameter descriptions, examples, and usage notes.

use crate::manifest::ToolManifest;

/// Generate markdown documentation for a single tool.
pub fn generate_tool_doc(tool: &ToolManifest) -> String {
    let mut doc = String::new();

    // Title
    doc.push_str(&format!("# {}\n\n", tool.name));

    // Description
    doc.push_str(&format!("{}\n\n", tool.description));

    // Metadata table
    doc.push_str("## 元信息\n\n");
    doc.push_str("| 属性 | 值 |\n");
    doc.push_str("| --- | --- |\n");
    doc.push_str(&format!("| ID | `{}` |\n", tool.id));
    doc.push_str(&format!("| 版本 | {} |\n", tool.version));
    doc.push_str(&format!("| 分类 | {:?} |\n", tool.category));
    if let Some(ref pack) = tool.pack_id {
        doc.push_str(&format!("| 工具包 | {} |\n", pack));
    }
    if !tool.platform.is_empty() {
        let platforms: Vec<String> = tool.platform.iter().map(|p| format!("{:?}", p)).collect();
        doc.push_str(&format!("| 平台 | {} |\n", platforms.join(", ")));
    }
    if !tool.dependencies.is_empty() {
        doc.push_str(&format!("| 依赖 | {} |\n", tool.dependencies.join(", ")));
    }
    doc.push('\n');

    // Annotations
    let has_annotations = tool.annotations.read_only_hint
        || tool.annotations.destructive_hint
        || tool.annotations.open_world_hint
        || tool.annotations.requires_admin;

    if has_annotations {
        doc.push_str("## 权限注解\n\n");
        if tool.annotations.read_only_hint {
            doc.push_str("- ✅ 只读操作\n");
        }
        if tool.annotations.destructive_hint {
            doc.push_str("- ⚠️ 破坏性操作\n");
        }
        if tool.annotations.open_world_hint {
            doc.push_str("- 🌐 开放世界（可能访问外部资源）\n");
        }
        if tool.annotations.requires_admin {
            doc.push_str("- 🔒 需要管理员权限\n");
        }
        doc.push('\n');
    }

    // Input schema
    doc.push_str("## 输入参数\n\n");
    if let Some(schema) = tool.input_schema.as_object() {
        if let Some(properties) = schema.get("properties").and_then(|p| p.as_object()) {
            if properties.is_empty() {
                doc.push_str("此工具不需要输入参数。\n\n");
            } else {
                doc.push_str("| 参数 | 类型 | 描述 |\n");
                doc.push_str("| --- | --- | --- |\n");

                let required = schema
                    .get("required")
                    .and_then(|r| r.as_array())
                    .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
                    .unwrap_or_default();

                for (name, prop) in properties {
                    let prop_type = prop.get("type").and_then(|t| t.as_str()).unwrap_or("any");
                    let description = prop
                        .get("description")
                        .and_then(|d| d.as_str())
                        .unwrap_or("-");
                    let required_mark = if required.contains(&name.as_str()) {
                        "（必需）"
                    } else {
                        ""
                    };
                    doc.push_str(&format!(
                        "| `{}` | {} {} | {} |\n",
                        name, prop_type, required_mark, description
                    ));
                }
                doc.push('\n');
            }
        } else {
            doc.push_str("此工具不需要输入参数。\n\n");
        }
    }

    // Execution policy
    doc.push_str("## 执行策略\n\n");
    doc.push_str(&format!("- 超时：{}ms\n", tool.execution.timeout_ms));
    doc.push_str(&format!(
        "- 可取消：{}\n",
        if tool.execution.cancellable {
            "是"
        } else {
            "否"
        }
    ));
    doc.push_str(&format!(
        "- 最大输出：{} 字节\n",
        tool.execution.max_output_bytes
    ));

    doc
}

/// Generate a table of contents for multiple tools.
pub fn generate_toc(tools: &[ToolManifest]) -> String {
    let mut toc = String::from("# 工具目录\n\n");

    for tool in tools {
        toc.push_str(&format!("- [{}](#{})\n", tool.name, tool.id));
    }

    toc
}

/// Generate complete documentation for a set of tools.
pub fn generate_docs(tools: &[ToolManifest]) -> String {
    let mut doc = generate_toc(tools);
    doc.push_str("\n---\n\n");

    for tool in tools {
        doc.push_str(&generate_tool_doc(tool));
        doc.push_str("\n---\n\n");
    }

    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ExecutionPolicy, ExecutorRef, ToolAnnotations, ToolCategory};

    #[test]
    fn generate_tool_doc_produces_markdown() {
        let tool = ToolManifest {
            id: "test_tool".into(),
            name: "Test Tool".into(),
            description: "A test tool for documentation.".into(),
            version: "1.0.0".into(),
            category: ToolCategory::Developer,
            pack_id: Some("test-pack".into()),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "The name parameter"
                    }
                },
                "required": ["name"]
            }),
            output_schema: None,
            executor: ExecutorRef::Native {
                function: "test_fn".into(),
            },
            platform: vec![],
            dependencies: vec![],
            annotations: ToolAnnotations::default(),
            execution: ExecutionPolicy::default(),
        };

        let doc = generate_tool_doc(&tool);
        assert!(doc.contains("# Test Tool"));
        assert!(doc.contains("A test tool for documentation."));
        assert!(doc.contains("`test_tool`"));
        assert!(doc.contains("`name`"));
    }
}
