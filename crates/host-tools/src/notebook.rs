//! Jupyter notebook editing tool.

use std::fs;
use std::path::Path;

use omp_rpc::{HostTool, HostToolOutput};
use serde_json::{Map, Value, json};

use crate::{optional_string, require_string, string_param, optional_string_param};

/// Edit a Jupyter notebook cell.
///
/// Replaces the contents of a specific cell in a .ipynb file. Can also insert
/// new cells or delete existing ones. Useful for data science workflows where
/// notebooks are the primary artifact.
pub fn notebook_edit_tool() -> HostTool {
    HostTool::new(
        "NotebookEdit",
        "Edit a Jupyter notebook (.ipynb). Replace the contents of a specific cell, \
         insert a new cell, or delete a cell. Cell IDs are shown in the notebook UI.",
        parameters_schema(),
        |args, _ctx| {
            let notebook_path = require_string(&args, "notebook_path")?;
            let cell_id = optional_string(&args, "cell_id");
            let new_source = require_string(&args, "new_source")?;
            let edit_mode = optional_string(&args, "edit_mode").unwrap_or_else(|| "replace".into());
            let cell_type = optional_string(&args, "cell_type");

            match edit_notebook(&notebook_path, cell_id.as_deref(), &new_source, &edit_mode, cell_type.as_deref()) {
                Ok(message) => Ok(HostToolOutput::Text(message)),
                Err(err) => Ok(HostToolOutput::Text(format!("Error editing notebook: {err}"))),
            }
        },
    )
    .label("Edit notebook")
}

fn parameters_schema() -> Map<String, Value> {
    let mut properties = Map::new();
    properties.insert(
        "notebook_path".into(),
        string_param("Absolute path to the .ipynb file"),
    );
    properties.insert(
        "cell_id".into(),
        optional_string_param("The ID of the cell to edit (shown in notebook UI). Omit for insert."),
    );
    properties.insert(
        "new_source".into(),
        string_param("The new source code or markdown for the cell"),
    );
    properties.insert(
        "edit_mode".into(),
        optional_string_param("Edit mode: 'replace' (default), 'insert', or 'delete'"),
    );
    properties.insert(
        "cell_type".into(),
        optional_string_param("Cell type for insert: 'code' or 'markdown'. Defaults to current cell type."),
    );

    json!({
        "type": "object",
        "properties": properties,
        "required": ["notebook_path", "new_source"]
    })
    .as_object()
    .unwrap()
    .clone()
}

/// Edit a notebook cell.
fn edit_notebook(
    path: &str,
    cell_id: Option<&str>,
    new_source: &str,
    edit_mode: &str,
    cell_type: Option<&str>,
) -> Result<String, String> {
    let notebook_path = Path::new(path);
    if !notebook_path.exists() {
        return Err(format!("notebook not found: {path}"));
    }

    let content = fs::read_to_string(notebook_path)
        .map_err(|e| format!("failed to read notebook: {e}"))?;

    let mut notebook: Value = serde_json::from_str(&content)
        .map_err(|e| format!("invalid notebook JSON: {e}"))?;

    let cells = notebook
        .get_mut("cells")
        .and_then(|c| c.as_array_mut())
        .ok_or("notebook has no cells array")?;

    match edit_mode {
        "replace" => {
            let cell_id = cell_id.ok_or("cell_id is required for replace mode")?;
            let cell = find_cell_mut(cells, cell_id)?;
            set_cell_source(cell, new_source);
            Ok(format!("Replaced cell {cell_id}"))
        }
        "insert" => {
            let new_cell = create_cell(cell_type.unwrap_or("code"), new_source);
            if let Some(cell_id) = cell_id {
                let index = find_cell_index(cells, cell_id)?;
                cells.insert(index + 1, new_cell);
                Ok(format!("Inserted cell after {cell_id}"))
            } else {
                cells.push(new_cell);
                Ok("Inserted cell at end".into())
            }
        }
        "delete" => {
            let cell_id = cell_id.ok_or("cell_id is required for delete mode")?;
            let index = find_cell_index(cells, cell_id)?;
            cells.remove(index);
            Ok(format!("Deleted cell {cell_id}"))
        }
        _ => Err(format!("unknown edit_mode: {edit_mode}")),
    }?;

    // Write back.
    let updated = serde_json::to_string_pretty(&notebook)
        .map_err(|e| format!("failed to serialize notebook: {e}"))?;

    fs::write(notebook_path, updated)
        .map_err(|e| format!("failed to write notebook: {e}"))?;

    Ok(format!("Notebook updated: {path}"))
}

/// Find a cell by its ID.
fn find_cell_mut<'a>(cells: &'a mut [Value], cell_id: &str) -> Result<&'a mut Value, String> {
    cells
        .iter_mut()
        .find(|cell| {
            cell.get("id")
                .and_then(|id| id.as_str())
                .map(|id| id == cell_id)
                .unwrap_or(false)
        })
        .ok_or_else(|| format!("cell not found: {cell_id}"))
}

/// Find a cell's index by ID.
fn find_cell_index(cells: &[Value], cell_id: &str) -> Result<usize, String> {
    cells
        .iter()
        .position(|cell| {
            cell.get("id")
                .and_then(|id| id.as_str())
                .map(|id| id == cell_id)
                .unwrap_or(false)
        })
        .ok_or_else(|| format!("cell not found: {cell_id}"))
}

/// Set a cell's source.
fn set_cell_source(cell: &mut Value, source: &str) {
    // Jupyter notebooks store source as an array of lines.
    let lines: Vec<Value> = source
        .lines()
        .enumerate()
        .map(|(i, line)| {
            // Each line except the last needs a newline.
            if i < source.lines().count() - 1 {
                json!(format!("{line}\n"))
            } else {
                json!(line)
            }
        })
        .collect();

    if let Some(obj) = cell.as_object_mut() {
        obj.insert("source".into(), json!(lines));
    }
}

/// Create a new cell.
fn create_cell(cell_type: &str, source: &str) -> Value {
    let lines: Vec<Value> = source
        .lines()
        .enumerate()
        .map(|(i, line)| {
            if i < source.lines().count() - 1 {
                json!(format!("{line}\n"))
            } else {
                json!(line)
            }
        })
        .collect();

    let id = generate_cell_id();

    match cell_type {
        "markdown" => json!({
            "cell_type": "markdown",
            "metadata": {},
            "source": lines,
            "id": id
        }),
        _ => json!({
            "cell_type": "code",
            "execution_count": null,
            "metadata": {},
            "outputs": [],
            "source": lines,
            "id": id
        }),
    }
}

/// Generate a random cell ID (8 characters).
fn generate_cell_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    format!("{seed:08x}")[..8].to_string()
}
