//! `propose` composes its GLB before taking the write lock, then checks under
//! the lock that the catalog it composed from is still the one in force.
use botty_shop::view::Pick;
use botty_shop::{Action, Channel, Shop};
use serde_json::json;
use std::process::Command;

fn cli(keys: &std::path::Path, project: &std::path::Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_botty-shop"))
        .env("BOTTY_SHOP_KEYS", keys)
        .env("BOTTY_SHOP_SIGNER", "maker")
        .arg("--project")
        .arg(project)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn catalog_edit_between_composing_and_committing_is_refused() {
    let keys = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("shop");
    cli(keys.path(), dir.path(), &["key", "new", "maker"]);
    cli(keys.path(), &project, &["init"]);
    // This test binary runs this one test, so no other thread reads the
    // environment while it is set.
    unsafe {
        std::env::set_var("BOTTY_SHOP_KEYS", keys.path());
        std::env::set_var("BOTTY_SHOP_SIGNER", "maker");
    }
    let shop = Shop::open(&project, Channel::Cli).unwrap();
    let propose = |name: &str| -> Action {
        serde_json::from_value(json!({"propose": {"trim": "street", "name": name}})).unwrap()
    };

    // Composed and committed with no edit in between: stored.
    let prepared = shop.prepare(&propose("first"));
    let stored = shop
        .serve_prepared(propose("first"), prepared, &Pick::default(), false)
        .unwrap();
    assert_eq!(stored.json["stored"], true);

    // A catalog edit after composing: refused, and nothing is stored.
    let action =
        serde_json::from_value(json!({"propose": {"trim": "rally", "name": "second"}})).unwrap();
    let prepared = shop.prepare(&action);
    let catalog = project.join("botty.json");
    let mut edited: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&catalog).unwrap()).unwrap();
    edited["trims"]["rally"]["select"]["Front"] = json!("nose.stock@1");
    std::fs::write(&catalog, serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
    let refused = shop
        .serve_prepared(action, prepared, &Pick::default(), false)
        .err()
        .unwrap();
    let refusal = refused
        .downcast_ref::<botty_shop::refusal::Refusal>()
        .unwrap();
    assert_eq!(refusal.code, "catalog-changed");
    let listed = shop
        .run(serde_json::from_value(json!({"list": {"kind": "candidates"}})).unwrap())
        .unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
}
