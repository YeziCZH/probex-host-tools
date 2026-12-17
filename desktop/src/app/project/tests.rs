// SPDX-License-Identifier: BSD-3-Clause

use super::*;

#[test]
fn nested_project_paths_use_forward_slashes() {
    let root = tempfile::tempdir().unwrap();
    let from = root.path().join("project");
    let nested = root.path().join("images").join("debug").join("app.bin");
    assert_eq!(
        relative_path(&from, &nested).unwrap().as_os_str(),
        "../images/debug/app.bin"
    );
}

#[test]
fn project_roundtrip_uses_portable_relative_paths_and_reports_missing_files() {
    let folder = tempfile::tempdir().unwrap();
    let original = folder.path().join("original");
    let moved = folder.path().join("moved");
    std::fs::create_dir_all(original.join("images")).unwrap();
    std::fs::write(original.join("images/app.bin"), [1, 2]).unwrap();
    let project = Project {
        schema_version: 1,
        target: serde_json::from_value(
            serde_json::json!({"vendor":"Test","label":"Part","board":false,"arm":true}),
        )
        .unwrap(),
        programmer: Programmer {
            image: Some(original.join("images/app.bin")),
            ..Default::default()
        },
        gdb: Gdb {
            svd: Some(original.join("missing.svd")),
            ..Default::default()
        },
        rtt: Default::default(),
        direct_watch: Default::default(),
        console_macros: vec![],
    };
    let file = original.join(".probex-project.json");
    project.clone().write(&file).unwrap();
    let original_contents = std::fs::read(&file).unwrap();
    let mut too_large = project;
    too_large.programmer.base_address = "0".repeat(MAX_PROJECT_BYTES);
    assert!(too_large.write(&file).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), original_contents);
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("images/app.bin"));
    std::fs::rename(original, &moved).unwrap();
    let moved_project = moved.join(".probex-project.json");
    let (loaded, missing) = Project::read(&moved_project).unwrap();
    let image = moved.join("images/app.bin").canonicalize().unwrap();
    assert_eq!(loaded.programmer.image.as_ref(), Some(&image));
    assert!(loaded.gdb.svd.is_none());
    assert_eq!(missing.len(), 1);
    let mut legacy: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&moved_project).unwrap()).unwrap();
    legacy["programmer"]["image"] = serde_json::json!(r"images\app.bin");
    std::fs::write(&moved_project, legacy.to_string()).unwrap();
    let (legacy, missing) = Project::read(&moved_project).unwrap();
    assert_eq!(legacy.programmer.image, Some(image));
    assert_eq!(missing.len(), 1);
}
