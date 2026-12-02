// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use altrun_probe::{
    management::{self, Validation},
    parse_entries,
};

#[test]
fn control_panel_presets_launch_through_control_exe() {
    use altrun_probe::launch::{LaunchContext, resolve_entry};

    let entries = parse_entries(include_str!("../assets/shortcuts.tsv")).unwrap();
    for (alias, parameters) in [
        ("AddRemoveProgram", "appwiz.cpl"),
        ("SystemProperty", "sysdm.cpl"),
    ] {
        let entry = entries.iter().find(|entry| entry.alias == alias).unwrap();
        assert!(altrun_probe::localization::is_key(&entry.name));
        let (request, _, _) = resolve_entry(entry, None, &LaunchContext::default()).unwrap();
        assert_eq!(request.file, "control.exe");
        assert_eq!(request.parameters, parameters);
    }
}

#[test]
fn upgrade_restores_disabled_commands_but_keeps_notes_out_of_search() {
    use altrun_probe::library::{self, EntryKind};
    let rows = parse_entries(concat!(
        "---\t\t\t0\tnone\tline\t\tseparator\t0\n",
        "hidden\tHidden command\tnotepad.exe\t0\tnone\tkeep-me\t\tseparator\t1\n",
        "notes\tPersonal note\t\t0\tnone\tnote\t\tseparator\t1\n",
        "live\tDisabled command\tcalc.exe\t0\tnone\tactive\t\tcommand\t0\n",
    ))
    .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].id, "keep-me");
    assert_eq!(rows[0].command, "notepad.exe");
    assert_eq!(rows[0].kind, EntryKind::Command);
    assert_eq!(rows[1].kind, EntryKind::Remark);
    assert_eq!(rows[1].name, "Personal note");
    assert_eq!(altrun_probe::SearchIndex::new(&rows).query(""), vec![0, 2]);
    assert_eq!(
        parse_entries(&library::serialize(&rows).unwrap()).unwrap(),
        rows
    );
}
#[test]
fn executable_added_from_explorer_keeps_path_and_arguments_separate() {
    use altrun_probe::{launch, library::ParamType};
    let path = std::env::current_dir()
        .unwrap()
        .join("target/folder with spaces/%p-tool.exe");
    let mut entry = management::from_path(&path).unwrap();
    entry.param_type = ParamType::Raw;
    let (request, _, _) = launch::resolve_entry(
        &entry,
        Some(r#""D:\A folder\document.txt""#),
        &launch::LaunchContext::default(),
    )
    .unwrap();
    assert_eq!(std::path::Path::new(&request.file), path);
    assert_eq!(request.parameters, r#""D:\A folder\document.txt""#);
    assert!(
        launch::resolve_entry(&entry, Some("a\nb"), &launch::LaunchContext::default(),).is_err()
    );
}

#[test]
fn validation_does_not_classify_network_system_or_search_targets_as_missing() {
    let rows=parse_entries("a\tA\t\\\\server\\file.exe\t0\nb\tB\tnotepad.exe\t0\nc\tC\thttps://example.com\t0\nd\tD\ttool.exe %p\t0\n").unwrap();
    for row in rows {
        assert!(matches!(
            management::validate(&row, std::path::Path::new(".")),
            Validation::Unconfirmed(_)
        ));
    }
}

#[cfg(windows)]
#[test]
fn missing_path_details_distinguish_target_and_open_with() {
    use altrun_probe::management::{PathInspection, RepairTarget};
    use std::path::Path;

    let base = std::env::current_dir().unwrap();
    let document = base.join("Cargo.toml");
    let missing = base.join("target/missing path/unknown-031.exe");
    let command = format!("tool\tTool\t\"{}\" --flag {{%p}}\t0\n", missing.display());
    let entries = parse_entries(&command).unwrap();
    let PathInspection::Missing(path) = management::inspect_path(&entries[0], &base) else {
        panic!("missing local command should be repairable");
    };
    assert_eq!(path.target, RepairTarget::Program);
    assert_eq!(Path::new(&path.path), missing);

    let mut entry = management::from_path(&document).unwrap();
    entry.open_target = Some(altrun_probe::library::OpenTarget::Document(Some(
        missing.to_string_lossy().into_owned(),
    )));
    let PathInspection::Missing(path) = management::inspect_path(&entry, &base) else {
        panic!("missing program associated with a document should be repairable");
    };
    assert_eq!(path.target, RepairTarget::OpenWith);
    assert_eq!(Path::new(&path.path), missing);

    let original = &entries[0];
    let repaired =
        management::replace_missing_path(original, RepairTarget::Program, &missing).unwrap();
    assert_eq!(repaired.id, original.id);
    assert!(repaired.command.ends_with(" --flag {%p}"));
    let repaired =
        management::replace_missing_path(&entry, RepairTarget::OpenWith, &missing).unwrap();
    assert_eq!(repaired.id, entry.id);
    assert_eq!(repaired.command, entry.command);

    let missing_document = base.join("target/missing path/unknown-031.txt");
    let entries =
        parse_entries(&format!("note\tNotes\t{}\t0", missing_document.display())).unwrap();
    let PathInspection::Missing(path) = management::inspect_path(&entries[0], &base) else {
        panic!("an unquoted document path with spaces should be repairable");
    };
    assert_eq!(path.target, RepairTarget::File);
    assert_eq!(Path::new(&path.path), missing_document);
    let repaired = management::replace_missing_path(&entries[0], path.target, &document).unwrap();
    assert_eq!(Path::new(&repaired.command), document);
}
#[test]
fn legacy_path_conversion_preserves_parameters_and_id() {
    let root = std::env::current_dir().unwrap();
    let path = root.join("target/folder with spaces/tool.exe");
    let mut entry = parse_entries(&format!(
        "tool\tTool\t\"{}\" --flag\t0\tnone",
        path.display()
    ))
    .unwrap()
    .remove(0);
    let id = entry.id.clone();
    assert!(entry.command.starts_with('"'));
    assert!(management::convert_path(&mut entry, &root, true).unwrap());
    assert!(entry.command.ends_with(" --flag"));
    assert_eq!(entry.id, id);
    assert!(management::convert_path(&mut entry, &root, false).unwrap());
    assert!(entry.command.contains("folder with spaces"));
}
#[test]
fn sent_documents_round_trip_without_interpreting_the_path_as_a_command() {
    use altrun_probe::{
        launch,
        library::{self, OpenTarget},
    };
    let base = std::env::current_dir().unwrap().join("target");
    let document = base.join("会议 %c 纪要.txt");
    let mut entry = management::from_path(&document).unwrap();
    assert_eq!(entry.command, document.to_str().unwrap());
    assert_eq!(entry.open_target, Some(OpenTarget::Document(None)));
    assert_eq!(entry.name, "会议 %c 纪要.txt");
    let (request, _, _) = launch::resolve_entry(&entry, None, &Default::default()).unwrap();
    assert_eq!(request.file, entry.command);
    assert!(request.parameters.is_empty());
    let program = std::env::current_exe()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    entry.open_target = Some(OpenTarget::Document(Some(program.clone())));
    let loaded = parse_entries(&library::serialize(&[entry.clone()]).unwrap()).unwrap();
    assert_eq!(loaded[0].open_target, entry.open_target);
    let (request, _, _) = launch::resolve_entry(&loaded[0], None, &Default::default()).unwrap();
    assert_eq!(request.file, program);
    assert_eq!(request.parameters, format!("\"{}\"", document.display()));
    assert!(!management::convert_path(&mut entry, &base, true).unwrap());
}
#[test]
fn open_directory_ignores_parameter_markers_in_the_argument_tail() {
    let root = std::env::current_dir().unwrap();
    let executable = root.join("target/folder with spaces/tool.exe");
    let command = format!(
        "\"{}\" --query {{%p}} --window {{%wt}}",
        executable.display()
    );
    assert_eq!(
        altrun_probe::local_target::directory(&command, &root).unwrap(),
        executable.parent().unwrap()
    );
    assert!(altrun_probe::local_target::directory("https://example.com", &root).is_err());
}
#[cfg(windows)]
#[test]
fn integration_status_and_rollback_use_isolated_namespaces() {
    use altrun_probe::integration::Integration;
    let root = std::env::current_dir()
        .unwrap()
        .join("target/integration-test");
    std::fs::create_dir_all(&root).unwrap();
    let name = format!("fixture-{}", std::process::id());
    let mut integration = Integration {
        registry: format!(r"Software\ALTRunModern\Tests\{name}"),
        name: name.clone(),
        send_to: root.join(format!("{name}.lnk")),
        executable: std::env::current_exe().unwrap(),
        data: root.join("shortcuts.tsv"),
    };
    integration.apply(false, false).unwrap();
    assert_eq!(integration.status().unwrap(), (false, false));
    integration.apply(true, true).unwrap();
    assert_eq!(integration.status().unwrap(), (true, true));
    integration.apply(false, false).unwrap();
    assert_eq!(integration.status().unwrap(), (false, false));
    integration.apply(false, true).unwrap();
    integration.apply(false, true).unwrap();
    assert_eq!(integration.status().unwrap(), (false, true));
    let moved = root.join(format!("{name} 新位置.exe"));
    std::fs::copy(&integration.executable, &moved).unwrap();
    integration.executable = moved;
    integration.apply(false, true).unwrap();
    let link = altrun_probe::management::from_path(&integration.send_to).unwrap();
    assert_eq!(std::path::Path::new(&link.command), integration.executable);
    assert_eq!(
        link.open_target,
        Some(altrun_probe::library::OpenTarget::LinkArguments(format!(
            "--enable-launch --data \"{}\" --add",
            integration.data.display()
        )))
    );
    integration.apply(false, false).unwrap();
    integration.apply(false, false).unwrap();
    assert_eq!(integration.status().unwrap(), (false, false));
    std::fs::remove_file(integration.executable).unwrap();
}

#[test]
#[cfg(windows)]
fn send_to_rename_migrates_same_profile_and_leaves_other_links_alone() {
    use altrun_probe::integration::Integration;
    let root = std::env::current_dir()
        .unwrap()
        .join("target/integration-rename");
    let root = root.join(std::process::id().to_string());
    std::fs::create_dir_all(&root).unwrap();
    let registry = format!(r"Software\ALTRunNext\Tests\{}", std::process::id());
    let previous = Integration {
        registry: registry.clone(),
        name: "ALTRunModern-123456789abcdef0".into(),
        send_to: root.join("ALTRunModern-123456789abcdef0.lnk"),
        executable: std::env::current_exe().unwrap(),
        data: root.join("shortcuts.tsv"),
    };
    let renamed = Integration {
        registry: registry.clone(),
        name: "ALTRunNext-123456789abcdef0".into(),
        send_to: root.join("ALTRunNext.lnk"),
        executable: previous.executable.clone(),
        data: previous.data.clone(),
    };
    let other = Integration {
        registry,
        name: "ALTRunNext-fedcba9876543210".into(),
        send_to: renamed.send_to.clone(),
        executable: renamed.executable.clone(),
        data: root.join("other.tsv"),
    };
    let original = root.join("ALTRun.lnk");
    std::fs::write(&original, b"leave alone").unwrap();
    previous.apply(true, true).unwrap();
    assert_eq!(renamed.status().unwrap(), (true, true));
    renamed.apply(true, true).unwrap();
    assert_eq!(previous.status().unwrap(), (false, false));
    assert_eq!(renamed.status().unwrap(), (true, true));
    assert_eq!(other.status().unwrap(), (false, false));
    other.apply(false, false).unwrap();
    assert!(renamed.send_to.exists());
    other.apply(false, true).unwrap();
    assert_eq!(other.status().unwrap(), (false, true));
    renamed.apply(false, false).unwrap();
    assert!(other.send_to.exists());
    other.apply(false, false).unwrap();
    assert!(!other.send_to.exists());
    assert_eq!(std::fs::read(original).unwrap(), b"leave alone");
}
