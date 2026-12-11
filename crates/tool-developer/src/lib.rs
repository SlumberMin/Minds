//! Developer Tools Pack — git, search, file, and image tools.
//!
//! These tools provide common developer workflows: version control operations,
//! code search, file inspection, and image processing. All tools are cross-platform
//! and use pure Rust implementations where possible.

use minds_tool_system::executor::NativeExecutor;
use minds_tool_system::manifest::ToolManifest;
use minds_tool_system::registry::ToolRegistry;

mod build;
mod file;
mod git;
mod image;
mod search;

/// Register all developer tools with the registry and executor.
pub fn register(registry: &mut ToolRegistry, executor: &mut NativeExecutor) {
    // Git tools
    registry.register(git::git_status_manifest());
    registry.register(git::git_diff_manifest());
    executor.register("git_status", git::git_status_fn);
    executor.register("git_diff", git::git_diff_fn);

    // Search tools
    registry.register(search::find_files_manifest());
    registry.register(search::search_code_manifest());
    executor.register("find_files", search::find_files_fn);
    executor.register("search_code", search::search_code_fn);

    // File tools
    registry.register(file::file_info_manifest());
    executor.register("file_info", file::file_info_fn);

    // Image tools
    registry.register(image::image_info_manifest());
    registry.register(image::image_resize_manifest());
    executor.register("image_info", image::image_info_fn);
    executor.register("image_resize", image::image_resize_fn);

    // Build tools
    registry.register(build::run_tests_manifest());
    registry.register(build::check_types_manifest());
    executor.register("run_tests", build::run_tests_fn);
    executor.register("check_types", build::check_types_fn);
}

/// Get all developer tool manifests.
pub fn manifests() -> Vec<ToolManifest> {
    vec![
        git::git_status_manifest(),
        git::git_diff_manifest(),
        search::find_files_manifest(),
        search::search_code_manifest(),
        file::file_info_manifest(),
        image::image_info_manifest(),
        image::image_resize_manifest(),
        build::run_tests_manifest(),
        build::check_types_manifest(),
    ]
}
