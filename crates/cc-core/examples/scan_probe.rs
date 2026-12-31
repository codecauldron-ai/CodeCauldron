use std::path::Path;

fn main() {
    let path = std::env::args().nth(1).expect("project path argument");
    let started = std::time::Instant::now();
    let output = cc_core::scanner::scan_project(Path::new(&path), "probe", 1)
        .expect("scan project");
    let elapsed = started.elapsed().as_millis();
    println!(
        "language={} framework={} package_manager={} seen={} indexed={} truncated={} bytes={} elapsed_ms={}",
        output.card.tech_stack.language,
        output.card.tech_stack.framework,
        output.card.tech_stack.package_manager,
        output.card.scan_stats.seen,
        output.card.scan_stats.indexed,
        output.card.scan_stats.truncated,
        output.card.scan_stats.bytes,
        elapsed
    );
    println!("commands={:?}", output.card.commands);
    println!("rules={:?}", output.card.rules.iter().map(|rule| rule.file.clone()).collect::<Vec<_>>());
    println!("versions={:?}", output.card.tech_stack.versions);
}
