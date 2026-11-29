//! A deleted folder reaches the server as one event for the folder, not for the files in it.

mod common;

use std::fs;
use std::path::PathBuf;

use common::{Client, uri};
use serde_json::{Value, json};

const SHARED: &str = "namespace = Shared\n[ResourceBlendCopy]\n";

/// A workspace of two files defining the same section, removed when the test ends.
struct Workspace {
    root: PathBuf,
}

impl Workspace {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("xxmi-lsp-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Dev")).unwrap();
        fs::create_dir_all(root.join("Zed")).unwrap();
        fs::write(root.join("Dev/gone.ini"), SHARED).unwrap();
        fs::write(root.join("Zed/kept.ini"), SHARED).unwrap();
        Self {
            root: root.canonicalize().unwrap(),
        }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn has_duplicate(diagnostics: &Value) -> bool {
    diagnostics
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "XM107")
}

#[test]
fn deleting_a_folder_clears_the_duplicates_it_caused() {
    let workspace = Workspace::new();
    let kept = uri(&workspace.root.join("Zed/kept.ini"));

    let mut client = Client::start();
    client.request(
        "initialize",
        json!({
            "processId": null,
            "rootUri": uri(&workspace.root),
            "workspaceFolders": [{ "uri": uri(&workspace.root), "name": "w" }],
            "capabilities": { "workspace": { "configuration": true } },
        }),
    );
    client.notify("initialized", json!({}));
    let item = json!({ "uri": kept, "languageId": "migoto", "version": 1, "text": SHARED });
    client.notify("textDocument/didOpen", json!({ "textDocument": item }));
    client.diagnostics_until(&kept, has_duplicate);

    fs::remove_dir_all(workspace.root.join("Dev")).unwrap();
    let folder = uri(&workspace.root.join("Dev"));
    let deleted = json!({ "changes": [{ "uri": folder, "type": 3 }] });
    client.notify("workspace/didChangeWatchedFiles", deleted);

    client.diagnostics_until(&kept, |found| !has_duplicate(found));
}
