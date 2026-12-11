use std::time::Instant;
fn main() {
    let root = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let start = Instant::now();
    let map = minds_repo_map::RepoMap::build(std::path::Path::new(&root));
    let elapsed = start.elapsed();
    let rendered = map.render(&[], 1000);
    println!(
        "files_with_symbols={} symbols={} build_ms={} rendered_chars={} rendered_tokens~={}",
        map.file_count(),
        map.symbols().len(),
        elapsed.as_millis(),
        rendered.len(),
        rendered.len() / 4
    );
}
