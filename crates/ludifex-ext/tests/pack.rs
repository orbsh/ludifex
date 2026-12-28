use ludifex_ext::{PackId, PackManifest, PackRefusal, PackVersion, VersionRange, admit};

const HOST: PackVersion = PackVersion::new(1, 4, 0);

fn manifest(id: &str, compat: VersionRange) -> PackManifest {
    PackManifest {
        id: PackId::new(id),
        version: PackVersion::new(2, 1, 0),
        source: "workshop".to_string(),
        compat,
    }
}

#[test]
fn an_incompatible_pack_version_is_refused() {
    let required = VersionRange::new(PackVersion::new(1, 0, 0), PackVersion::new(1, 2, 0));
    let pack = manifest("elems", required);
    assert_eq!(
        admit(&pack, &HOST, false),
        Err(PackRefusal::Incompatible {
            required,
            host: HOST,
        })
    );
}

#[test]
fn a_recalled_pack_is_refused_at_load() {
    let compat = VersionRange::new(PackVersion::new(1, 0, 0), PackVersion::new(1, 9, 0));
    let pack = manifest("elems", compat);
    assert_eq!(admit(&pack, &HOST, true), Err(PackRefusal::Recalled));
    assert!(admit(&pack, &HOST, false).is_ok());
}

#[test]
fn a_content_pack_and_a_logic_extension_share_the_same_manifest() {
    let compat = VersionRange::new(PackVersion::new(1, 0, 0), PackVersion::new(1, 9, 0));
    let data_pack = manifest("reaction-table", compat);
    let logic_extension = PackManifest {
        id: PackId::new("magic-script"),
        ..data_pack.clone()
    };
    assert!(admit(&data_pack, &HOST, false).is_ok());
    assert!(admit(&logic_extension, &HOST, false).is_ok());
}

#[test]
fn a_pack_without_a_source_is_refused() {
    let compat = VersionRange::new(PackVersion::new(1, 0, 0), PackVersion::new(1, 9, 0));
    let mut pack = manifest("elems", compat);
    pack.source = "  ".to_string();
    assert_eq!(admit(&pack, &HOST, false), Err(PackRefusal::UnknownSource));
}
