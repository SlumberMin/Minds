//! Jupyter notebook editing.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

/// Edit a notebook cell.
pub fn edit_notebook(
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

    let content =
        fs::read_to_string(notebook_path).map_err(|e| format!("failed to read notebook: {e}"))?;

    let mut notebook: Value =
        serde_json::from_str(&content).map_err(|e| format!("invalid notebook JSON: {e}"))?;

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

    fs::write(notebook_path, updated).map_err(|e| format!("failed to write notebook: {e}"))?;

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
