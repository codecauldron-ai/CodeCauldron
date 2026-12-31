use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let raw_dir = PathBuf::from(args.get(1).expect("raw dir argument"));
    let output = PathBuf::from(args.get(2).expect("output json argument"));
    let manifest_text = fs::read_to_string(raw_dir.join("manifest.json")).expect("read manifest.json");
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text).expect("parse manifest");
    let entries = manifest.as_array().expect("manifest array");
    let mut bodies = Vec::new();
    let mut queries = Vec::new();
    for entry in entries {
        let file = entry["file"].as_str().expect("file field");
        let query = entry["query"].as_str().expect("query field");
        let page = entry["page"].as_u64().unwrap_or(1);
        let Ok(text) = fs::read_to_string(raw_dir.join(file)) else {
            continue;
        };
        let label = if page > 1 { format!("{query} (page {page})") } else { query.to_string() };
        bodies.push((label.clone(), text));
        queries.push(label);
    }
    let mut payload = cc_core::skill_market::build_market_from_search_bodies(&bodies, queries)
        .expect("build market payload");
    let mut translated = 0usize;
    if let Some(translation_path) = args.get(3) {
        let translation_text =
            fs::read_to_string(translation_path).expect("read Chinese translation cache");
        let translations: HashMap<String, String> =
            serde_json::from_str(&translation_text).expect("parse Chinese translation cache");
        for item in &mut payload.items {
            if let Some(zh) = translations.get(&item.repo)
                && !zh.trim().is_empty()
            {
                item.description_zh = zh.trim().to_string();
                translated += 1;
            }
        }
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).expect("create output dir");
    }
    fs::write(&output, serde_json::to_string(&payload).expect("serialize payload")).expect("write payload");
    println!(
        "items={} scanned={} categories_non_empty={} bytes={}",
        payload.items.len(),
        payload.scanned,
        payload.categories.iter().filter(|category| category.count > 0).count(),
        fs::metadata(&output).map(|meta| meta.len()).unwrap_or(0)
    );
    for category in &payload.categories {
        println!("  {:<18} {} ({}) {}", category.key, category.label_zh, category.label_en, category.count);
    }
    let curated_count = payload.items.iter().filter(|item| item.curated).count();
    println!("curated={curated_count} translated={translated}");
    for item in payload.items.iter().take(8) {
        println!("  {} stars={} category={}", item.repo, item.stars, item.category);
    }
}
